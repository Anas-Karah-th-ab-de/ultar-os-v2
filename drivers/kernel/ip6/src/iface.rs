//! IPv6 state of one interface: autoconfiguration (RFC 4862), routers, prefixes, name servers.
//!
//! **Addresses say nothing about the device.** Every interface identifier is random, never made from
//! the Ethernet address, new after every change of the network, and a public address is replaced
//! after a day (RFC 8981); the old one stays valid for another day for connections that use it.
//!
//! Bounds: 16 addresses, 8 routers, 16 prefixes, 4 name servers – what a flood of advertisements
//! brings beyond that is ignored, what is known stays.
//!
//! Addresses are kept as on the wire (without the kernel's zone).

use crate::addr::{self, V6};
use crate::dhcp6::{Client, Want};
use crate::nd::{self, Advert, Message, Prefix};
use crate::neigh::{Look, Table};
use crate::packet::Head;
use crate::MIN_MTU;
use alloc::vec::Vec;

mod given;
mod tunnel;
pub use given::{setting, Fixed, Given};
pub use tunnel::{tunnel, Tunnel};

const MAX_ADDRESSES: usize = 16;
const MAX_ROUTERS: usize = 8;
const MAX_PREFIXES: usize = 16;
const MAX_DNS: usize = 4;
/// Wait for somebody else who has a new address (RFC 4862 §5.1), in ms.
pub const DETECT: u64 = 1_000;
/// Duplicates in a row until the interface gives up.
const MAX_CONFLICTS: u8 = 3;
/// Age at which a public address is replaced, and how long the old one lives on.
pub const DAY: u64 = 86_400_000;
const TWO_HOURS: u64 = 7_200_000;
/// A router that does not answer is passed over this long, if there is another.
const PASS_OVER: u64 = 60_000;
/// Largest MTU used (Ethernet).
const MAX_MTU: u32 = 1500;
/// A given address somebody else has is looked for again after this time.
const LOOK_AGAIN: u64 = 60_000;

/// Where an address is from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    /// formed here
    Auto,
    /// from a DHCPv6 server
    Dhcp,
    /// set by a person
    Fixed,
}

/// An address of the interface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Address {
    /// the address
    pub ip: V6,
    /// its prefix length
    pub len: u8,
    /// where it is from
    pub origin: Origin,
    /// a fixed one that somebody else has: `tentative` is the time of the next search
    double: bool,
    /// until when (ms) it is looked for a duplicate: not used before
    tentative: Option<u64>,
    born: u64,
    preferred: u64,
    valid: u64,
    /// replaced by a newer one: its times are not extended any more
    retired: bool,
}

impl Address {
    /// Whether it may be used.
    pub fn usable(&self) -> bool {
        self.tentative.is_none()
    }

    /// Whether somebody else has it (a fixed one stays, unused, until they give it up).
    pub fn double(&self) -> bool {
        self.double
    }

    /// Whether new connections should not start from it.
    pub fn deprecated(&self, now: u64) -> bool {
        self.preferred <= now
    }
}

#[derive(Clone, Copy)]
struct Router {
    ip: V6,
    preference: i8,
    until: u64,
    pass_over: u64,
}

/// Where a packet goes on the link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// To this Ethernet address.
    To([u8; 6]),
    /// The neighbour is being asked for: keep the packet for the next round.
    Wait,
    /// Nobody there, or no way at all.
    No,
}

/// The state of one interface.
#[derive(Default)]
pub struct Iface {
    pub(crate) on: bool,
    mac: [u8; 6],
    pub(crate) addresses: Vec<Address>,
    routers: Vec<Router>,
    prefixes: Vec<(V6, u8, u64)>,
    dns: Vec<(V6, u64)>,
    mtu: Option<u32>,
    hops: u8,
    pub(crate) managed: bool,
    pub(crate) neighbours: Table<V6>,
    /// questions for a router so far and when the next one is due
    ask_router: (u8, u64),
    pub(crate) conflicts: u8,
    pub(crate) dhcp: Client,
    given: Option<Given>,
    /// packets to send: Ethernet destination, IPv6 packet
    out: Vec<([u8; 6], Vec<u8>)>,
}

/// `secs` from `now` (0xffffffff: for ever).
fn until(now: u64, secs: u32) -> u64 {
    if secs == u32::MAX {
        u64::MAX
    } else {
        now + u64::from(secs) * 1000
    }
}

/// A random interface identifier, none of the reserved ones (RFC 5453).
fn identifier(random: &mut dyn FnMut() -> u64) -> u64 {
    loop {
        let i = random();
        if i != 0 && i >> 24 != 0x02_005e_fffe && i >> 7 != 0xfdff_ffff_ffff_ff80 >> 7 {
            return i;
        }
    }
}

/// Whether addresses may be formed from a prefix: no link-local, multicast or special range.
fn usable_prefix(p: V6) -> bool {
    p[0] != 0 && !addr::is_multicast(p) && !addr::is_link_local(p)
}

impl Iface {
    /// The link came up: a link-local address first.
    pub fn start(&mut self, mac: [u8; 6], now: u64, random: &mut dyn FnMut() -> u64) {
        self.stop();
        if self.mac != mac {
            self.dhcp.rename(random);
        }
        (self.on, self.mac) = (true, mac);
        if self.apply_tunnel(now) {
            return;
        }
        let link = [0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        self.form(link, u64::MAX, u64::MAX, now, random);
        self.ask_router = (0, now + DETECT);
        self.apply_fixed(now);
    }

    /// The link is gone: everything learned from it goes as well. What a person set stays.
    pub fn stop(&mut self) {
        self.neighbours.retain(|_| false);
        self.dhcp.stop();
        *self = Iface {
            mac: self.mac,
            neighbours: core::mem::take(&mut self.neighbours),
            dhcp: core::mem::take(&mut self.dhcp),
            given: self.given.take(),
            ..Iface::default()
        };
    }

    /// Whether it was started.
    pub fn running(&self) -> bool {
        self.on
    }

    /// Whether it was started with this Ethernet address (a WLAN card may change it).
    pub fn has_mac(&self, mac: [u8; 6]) -> bool {
        self.mac == mac
    }

    /// The packets to send since the last call: Ethernet destination and IPv6 packet.
    pub fn take_out(&mut self) -> Vec<([u8; 6], Vec<u8>)> {
        core::mem::take(&mut self.out)
    }

    fn say_to_group(&mut self, group: V6, packet: Vec<u8>) {
        self.out.push((addr::multicast_mac(group), packet));
    }

    /// A new address in `prefix` (the first 64 bits), looked for in the network first.
    fn form(&mut self, prefix: V6, preferred: u64, valid: u64, now: u64, random: &mut dyn FnMut() -> u64) {
        if self.addresses.len() >= MAX_ADDRESSES {
            return;
        }
        let mut ip = prefix;
        ip[8..].copy_from_slice(&identifier(random).to_be_bytes());
        self.add(ip, 64, Origin::Auto, preferred, valid, now);
    }

    /// Another address, looked for in the network before it is used.
    fn add(&mut self, ip: V6, len: u8, origin: Origin, preferred: u64, valid: u64, now: u64) {
        if self.addresses.len() >= MAX_ADDRESSES {
            return;
        }
        let tentative = Some(now + DETECT);
        self.addresses.push(Address {
            ip,
            len,
            origin,
            double: false,
            tentative,
            born: now,
            preferred,
            valid,
            retired: false,
        });
        self.report();
        self.search(ip);
    }

    /// "Does anybody have `ip`?"
    fn search(&mut self, ip: V6) {
        let group = addr::solicited_node(ip);
        self.say_to_group(group, nd::solicit(addr::ANY, group, ip, self.mac));
    }

    /// Tells the switches which groups are listened to.
    fn report(&mut self) {
        let mut groups: Vec<V6> = self.addresses.iter().map(|a| addr::solicited_node(a.ip)).collect();
        groups.dedup();
        let from = self.link_local().unwrap_or(addr::ANY);
        self.say_to_group(addr::MLD_ROUTERS, nd::listener_report(from, &groups));
    }

    /// The link-local address, once it is known to be alone.
    pub fn link_local(&self) -> Option<V6> {
        self.usable().map(|a| a.ip).find(|a| addr::is_link_local(*a))
    }

    fn usable(&self) -> impl Iterator<Item = &Address> {
        self.addresses.iter().filter(|a| a.usable())
    }

    /// The addresses in use.
    pub fn own(&self) -> Vec<V6> {
        self.usable().map(|a| a.ip).collect()
    }

    /// The addresses in use with their prefix length.
    pub fn listed(&self) -> Vec<(V6, u8)> {
        self.usable().map(|a| (a.ip, a.len)).collect()
    }

    /// Whether `ip` is one of them.
    pub fn is_own(&self, ip: V6) -> bool {
        self.usable().any(|a| a.ip == ip)
    }

    /// Whether a packet to the group `ip` is for this interface.
    pub fn listens(&self, ip: V6) -> bool {
        ip == addr::ALL_NODES || self.addresses.iter().any(|a| addr::solicited_node(a.ip) == ip)
    }

    /// Whether `ip` is on this link (link-local, or in an announced prefix), or behind this tunnel.
    pub fn on_link(&self, ip: V6) -> bool {
        self.on_link_by(ip).is_some()
    }

    /// How exactly it is known: the length of the longest prefix `ip` lies in.
    pub fn on_link_by(&self, ip: V6) -> Option<u8> {
        if addr::is_link_local(ip) || addr::is_multicast(ip) {
            return (self.tunnel().is_none() && addr::is_link_local(ip)).then_some(64);
        }
        let within = self.prefixes.iter().filter(|p| addr::same_prefix(p.0, ip, p.1));
        within.map(|p| p.1).max()
    }

    /// The name servers: those the router named or the person set, then those of the DHCPv6 server.
    pub fn dns(&self) -> impl Iterator<Item = V6> + '_ {
        let more = self.dhcp.dns().iter().filter(|d| self.dns.iter().all(|x| x.0 != **d));
        self.dns.iter().map(|d| d.0).chain(more.copied())
    }

    /// The routers, best first.
    pub fn routers(&self, now: u64) -> Vec<V6> {
        let mut r: Vec<&Router> = self.routers.iter().collect();
        r.sort_by_key(|r| (r.pass_over > now, -r.preference));
        r.iter().map(|r| r.ip).collect()
    }

    /// The prefixes on this link with their length.
    pub fn prefixes(&self) -> impl Iterator<Item = (V6, u8)> + '_ {
        self.prefixes.iter().map(|p| (p.0, p.1))
    }

    /// MTU of the link.
    pub fn mtu(&self) -> u32 {
        self.mtu.unwrap_or(MAX_MTU)
    }

    /// Hop limit of what is sent.
    pub fn hops(&self) -> u8 {
        if self.hops == 0 {
            64
        } else {
            self.hops
        }
    }

    /// The address packets to `dst` start from (RFC 6724 §5, the rules that matter for one
    /// interface): the same scope, not deprecated, private to private, the longest common prefix,
    /// the newest.
    pub fn source(&self, dst: V6, now: u64) -> Option<V6> {
        if addr::has_zone(dst) {
            return self.link_local();
        }
        self.usable()
            .filter(|a| !addr::is_link_local(a.ip))
            .min_by_key(|a| {
                (
                    a.deprecated(now),
                    addr::is_ula(a.ip) != addr::is_ula(dst),
                    !addr::same_prefix(a.ip, dst, 64),
                    core::cmp::Reverse(a.born),
                )
            })
            .map(|a| a.ip)
    }

    /// Whether there is a way to `dst` at all: on the link, or through a router.
    pub fn reaches(&self, dst: V6) -> bool {
        let group = addr::is_multicast(dst) && self.tunnel().is_none();
        self.on && (group || self.on_link(dst) || !self.routers.is_empty())
    }

    /// Where a packet from `src` to `dst` goes. Asks for the neighbour where needed (see
    /// [`Iface::take_out`]).
    pub fn way(&mut self, src: V6, dst: V6, now: u64) -> Way {
        if !self.on {
            return Way::No;
        }
        if self.tunnel().is_some() {
            // (its other end takes the packet out of the frame, whoever it is for)
            return if self.on_link(dst) { Way::To([0; 6]) } else { Way::No };
        }
        if addr::is_multicast(dst) {
            return Way::To(addr::multicast_mac(dst));
        }
        if self.on_link(dst) {
            return self.neighbour(src, dst, now);
        }
        // a router that does not answer is passed over: the next one
        for r in self.routers(now) {
            match self.neighbour(src, r, now) {
                Way::No => self.pass_over(r, now),
                w => return w,
            }
        }
        Way::No
    }

    fn pass_over(&mut self, router: V6, now: u64) {
        for r in self.routers.iter_mut().filter(|r| r.ip == router) {
            r.pass_over = now + PASS_OVER;
        }
    }

    fn neighbour(&mut self, src: V6, ip: V6, now: u64) -> Way {
        let look = self.neighbours.look(ip, now);
        // the question carries an address of this interface, never one a program made up
        let from = if self.is_own(src) { Some(src) } else { self.link_local() };
        if let (Look::Send { ask: true, .. } | Look::Wait { ask: true }, Some(from)) = (look, from) {
            match look {
                Look::Send { mac, .. } => self.out.push((mac, nd::solicit(from, ip, ip, self.mac))),
                _ => {
                    let group = addr::solicited_node(ip);
                    self.say_to_group(group, nd::solicit(from, group, ip, self.mac));
                }
            }
        }
        match look {
            Look::Send { mac, .. } => Way::To(mac),
            Look::Wait { .. } => Way::Wait,
            Look::Gone => Way::No,
        }
    }

    /// Time passed: addresses that nobody else has come into use, old things go, a router is asked
    /// for until one answers (RFC 4861 §6.3.7, then ever more rarely as in RFC 7559), a DHCPv6
    /// server is asked where there is one.
    pub fn tick(&mut self, now: u64, random: &mut dyn FnMut() -> u64) {
        if !self.on || self.tunnel().is_some() {
            return;
        }
        let had = self.link_local().is_some();
        let mut again = Vec::new();
        for a in self.addresses.iter_mut().filter(|a| a.tentative.is_some_and(|t| t <= now)) {
            if core::mem::take(&mut a.double) {
                a.tentative = Some(now + DETECT);
                again.push(a.ip);
            } else {
                a.tentative = None;
                self.conflicts = 0;
            }
        }
        again.into_iter().for_each(|ip| self.search(ip));
        if !had && self.link_local().is_some() {
            self.report(); // the first report had no sender
        }
        self.addresses.retain(|a| a.valid > now);
        self.routers.retain(|r| r.until > now);
        self.prefixes.retain(|p| p.2 > now);
        self.dns.retain(|d| d.1 > now);
        self.ask_server(now, random);
        let (tries, next) = self.ask_router;
        let wanted = self.routers.is_empty() && self.given.is_none();
        if let (Some(from), true) = (self.link_local(), wanted && now >= next) {
            self.say_to_group(addr::ALL_ROUTERS, nd::router_solicit(from, self.mac));
            self.ask_router = (tries.saturating_add(1), now + (4_000u64 << tries.min(10)).min(3_600_000));
        }
    }

    /// An ICMPv6 message `m` came in from Ethernet address `from` in a packet with head `h`.
    pub fn input(&mut self, h: &Head, m: &[u8], from: [u8; 6], now: u64, random: &mut dyn FnMut() -> u64) {
        // (an access point sends a station's own group frames back to it)
        if !self.on || from == self.mac || self.tunnel().is_some() {
            return;
        }
        if m.first() == Some(&130) && h.hops == 1 && addr::is_link_local(h.src) {
            // "who listens to what?" – at most one answer per look at the network
            if self.out.len() < 4 {
                self.report();
            }
            return;
        }
        match nd::parse(h, m) {
            Some(Message::Solicit { target, mac }) => self.solicited(h, target, mac, now, random),
            Some(Message::Neighbour { target, mac, solicited, replace }) => {
                if self.addresses.iter().any(|a| a.ip == target) {
                    self.duplicate(target, now, random);
                } else {
                    self.neighbours.answer(target, mac, solicited, replace, now);
                }
            }
            Some(Message::Router(a)) => self.advertised(h.src, &a, now, random),
            None => {}
        }
    }

    fn solicited(&mut self, h: &Head, target: V6, mac: Option<[u8; 6]>, now: u64, random: &mut dyn FnMut() -> u64) {
        let search = h.src == addr::ANY;
        if !self.is_own(target) {
            if search {
                self.duplicate(target, now, random); // both look for the same new address
            }
            return;
        }
        if search {
            let answer = nd::neighbour(target, addr::ALL_NODES, self.mac);
            self.say_to_group(addr::ALL_NODES, answer);
            return;
        }
        // only a neighbour gets into the table, with the address it says it is at
        let Some(mac) = mac.filter(|_| self.on_link(h.src) && !addr::is_multicast(h.src)) else { return };
        self.neighbours.asked_us(h.src, mac);
        self.out.push((mac, nd::neighbour(target, h.src, self.mac)));
    }

    /// Somebody else has `ip`. One in use is kept (anybody could claim that); one still looked for is
    /// given up for another – a fixed one waits until it is free.
    fn duplicate(&mut self, ip: V6, now: u64, random: &mut dyn FnMut() -> u64) {
        let Some(i) = self.addresses.iter().position(|a| a.ip == ip && !a.usable()) else { return };
        if self.addresses[i].origin == Origin::Fixed {
            let a = &mut self.addresses[i];
            (a.double, a.tentative) = (true, Some(now + LOOK_AGAIN));
            return;
        }
        let a = self.addresses.swap_remove(i);
        if a.origin == Origin::Dhcp {
            return self.dhcp.duplicate(now, random);
        }
        self.conflicts = self.conflicts.saturating_add(1);
        if self.conflicts < MAX_CONFLICTS {
            self.form(addr::masked(ip, 64), a.preferred, a.valid, now, random);
        }
    }

    fn advertised(&mut self, router: V6, a: &Advert, now: u64, random: &mut dyn FnMut() -> u64) {
        if a.hops != 0 {
            self.hops = a.hops;
        }
        self.managed = a.managed;
        if let Some(m) = a.mtu.filter(|m| (MIN_MTU..=MAX_MTU).contains(m)) {
            self.mtu = Some(m);
        }
        if self.given.is_some() {
            return;
        }
        let want = match (a.managed, a.other) {
            (true, _) => Want::Address,
            (_, true) => Want::Servers,
            _ => Want::Nothing,
        };
        self.dhcp.want(want, now, random);
        self.routers.retain(|r| r.ip != router || a.lifetime != 0);
        let end = until(now, a.lifetime.into());
        let room = self.routers.len() < MAX_ROUTERS;
        match self.routers.iter_mut().find(|r| r.ip == router) {
            Some(r) => (r.preference, r.until) = (a.preference, end),
            None if a.lifetime != 0 && room => {
                self.routers.push(Router { ip: router, preference: a.preference, until: end, pass_over: 0 });
            }
            None => {}
        }
        if let Some(mac) = a.mac {
            self.neighbours.asked_us(router, mac);
        }
        for (d, life) in &a.dns {
            self.dns.retain(|x| x.0 != *d);
            let fit = !addr::is_multicast(*d) && *d != addr::ANY && *d != addr::LOOPBACK;
            if *life != 0 && fit && self.dns.len() < MAX_DNS {
                self.dns.push((*d, until(now, *life)));
            }
        }
        for p in a.prefixes.iter().filter(|p| usable_prefix(p.prefix)) {
            self.prefix(p, now, random);
        }
    }

    fn prefix(&mut self, p: &Prefix, now: u64, random: &mut dyn FnMut() -> u64) {
        // (shorter than any real link's: everything would be looked for next door)
        if p.on_link && p.len >= 32 {
            self.prefixes.retain(|x| (x.0, x.1) != (p.prefix, p.len));
            if p.valid != 0 && self.prefixes.len() < MAX_PREFIXES {
                self.prefixes.push((p.prefix, p.len, until(now, p.valid)));
            }
        }
        if !p.auto || p.len != 64 || p.preferred > p.valid {
            return;
        }
        let (valid, preferred) = (until(now, p.valid), until(now, p.preferred));
        let mut current = false;
        let formed = |a: &&mut Address| {
            a.origin == Origin::Auto && !a.retired && addr::same_prefix(a.ip, p.prefix, 64)
        };
        for a in self.addresses.iter_mut().filter(formed) {
            if preferred > now && now.saturating_sub(a.born) >= DAY {
                a.retired = true;
                a.preferred = now;
                a.valid = a.valid.min(now + DAY);
                continue;
            }
            current = true;
            // a short time in an advertisement nobody can check must not end an address
            // (RFC 4862 §5.5.3 e)
            if valid > now + TWO_HOURS || valid > a.valid {
                a.valid = valid;
            } else if a.valid > now + TWO_HOURS {
                a.valid = now + TWO_HOURS;
            }
            a.preferred = preferred;
        }
        if !current && preferred > now && self.conflicts < MAX_CONFLICTS {
            self.form(p.prefix, preferred, valid, now, random);
        }
    }
}
