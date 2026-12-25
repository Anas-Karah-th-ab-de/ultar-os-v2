//! Addresses that are given and not formed here: the one a person set ([`Fixed`]) and the one of a
//! DHCPv6 server. Both are looked for in the network before they are used, like every other.

use super::{until, Address, Iface, Origin, Router, Tunnel};
use crate::addr::{self, Ip, V6};
use crate::dhcp6::{self, Lease, News};
use crate::packet::{self, Head};
use alloc::vec::Vec;

/// Most name servers beside a fixed address.
const MAX_DNS: usize = 4;

/// A fixed address, its way out and its name servers. With one the routers' advertisements say
/// nothing any more but the MTU of the link, and no DHCPv6 server is asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fixed {
    /// the address
    pub ip: V6,
    /// how many of its bits name the network on this link (1–128)
    pub len: u8,
    /// the router (`None`: this link only)
    pub gateway: Option<V6>,
    /// name servers
    pub dns: Vec<V6>,
}

/// What is set at an interface instead of what its network says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Given {
    /// the address of a person
    Fixed(Fixed),
    /// the interface is a tunnel
    Tunnel(Tunnel),
}

/// Whether a device can have `ip` under this name on a network.
pub(super) fn unicast(ip: V6) -> bool {
    ip != addr::ANY
        && ip != addr::LOOPBACK
        && !addr::is_multicast(ip)
        && !Ip::from_mapped(ip).is_loopback()
}

/// Reads what is written to an interface: `auto`, or `static <address>/<1-128> [router|-]
/// [server[,server]]`. The inner `None` stands for `auto`; `None`: neither.
pub fn setting(line: &str) -> Option<Option<Fixed>> {
    let mut w = line.split_whitespace();
    let first = w.next()?;
    if first == "auto" {
        return w.next().is_none().then_some(None);
    }
    let (ip, len) = w.next().filter(|_| first == "static")?.split_once('/')?;
    let ip = crate::parse_v6(ip).filter(|a| {
        unicast(*a) && !addr::is_link_local(*a) && matches!(Ip::from_mapped(*a), Ip::V6(_))
    })?;
    let len = len.parse().ok().filter(|l| (1..=128).contains(l))?;
    let gateway = match w.next() {
        None | Some("-") => None,
        Some(g) => Some(crate::parse_v6(g).filter(|g| unicast(*g) && *g != ip)?),
    };
    let dns = w.next().unwrap_or("").split(',').filter(|d| !d.is_empty());
    let dns = dns.map(|d| crate::parse_v6(d).filter(|d| unicast(*d)));
    let dns: Vec<V6> = dns.collect::<Option<_>>()?;
    (w.next().is_none() && dns.len() <= MAX_DNS).then_some(Some(Fixed { ip, len, gateway, dns }))
}

impl Iface {
    /// Something is set, or (`None`) the network decides again. The interface starts anew.
    pub fn give(&mut self, given: Option<Given>, now: u64, random: &mut dyn FnMut() -> u64) {
        self.given = given;
        if self.on {
            self.start(self.mac, now, random);
        }
    }

    /// The fixed address, if one is set.
    pub fn fixed(&self) -> Option<&Fixed> {
        match &self.given {
            Some(Given::Fixed(f)) => Some(f),
            _ => None,
        }
    }

    /// Puts the fixed address into the fresh state of a start.
    pub(super) fn apply_fixed(&mut self, now: u64) {
        let Some(f) = self.fixed().cloned() else { return };
        self.prefixes.push((addr::masked(f.ip, f.len), f.len, u64::MAX));
        if let Some(ip) = f.gateway {
            self.routers.push(Router { ip, preference: 0, until: u64::MAX, pass_over: 0 });
        }
        self.dns.extend(f.dns.iter().map(|d| (*d, u64::MAX)));
        self.add(f.ip, f.len, Origin::Fixed, u64::MAX, u64::MAX, now);
    }

    /// The question of the DHCPv6 client, when one is due.
    pub(super) fn ask_server(&mut self, now: u64, random: &mut dyn FnMut() -> u64) {
        let Some(from) = self.link_local() else { return };
        if let Some(m) = self.dhcp.tick(now, random) {
            let ports = (dhcp6::CLIENT_PORT, dhcp6::SERVER_PORT);
            let p = packet::udp(from, dhcp6::AGENTS, 1, ports, &m);
            self.say_to_group(dhcp6::AGENTS, p);
        }
    }

    /// A datagram to the port of the DHCPv6 client; `data`: what is in it. The checksum is the
    /// caller's to check.
    pub fn served(&mut self, h: &Head, data: &[u8], now: u64, random: &mut dyn FnMut() -> u64) {
        // servers and relay agents are on this link, and they answer the one who asked
        let mine = self.on && self.tunnel().is_none() && self.is_own(h.dst);
        if !mine || !addr::is_link_local(h.src) {
            return;
        }
        match self.dhcp.input(data, now, random) {
            News::Nothing => {}
            News::Lease(l) => self.lease(&l, now),
            News::Gone(ip) => self.addresses.retain(|a| a.origin != Origin::Dhcp || a.ip != ip),
        }
    }

    fn lease(&mut self, l: &Lease, now: u64) {
        let (preferred, valid) = (until(now, l.preferred), until(now, l.valid));
        self.addresses.retain(|a| a.origin != Origin::Dhcp || a.ip == l.ip);
        let known = |a: &&mut Address| a.origin == Origin::Dhcp && a.ip == l.ip;
        match self.addresses.iter_mut().find(known) {
            Some(a) => (a.preferred, a.valid) = (preferred, valid),
            // (the server says nothing about the link: only the routers' prefixes do)
            None => self.add(l.ip, 128, Origin::Dhcp, preferred, valid, now),
        }
    }
}
