//! IPv6 of the kernel (OFFEN-PLAN 3.18, `docs/archiv/integration/ipv6.md`): one `ultar_ip6::iface::Iface`
//! per network card, driven here with frames, time and random numbers – autoconfiguration, the
//! DHCPv6 client, a fixed address; which card and which address a packet takes; ICMPv6. Sockets are
//! the same as for IPv4 (`socket.rs`, `socket/family.rs`).
//!
//! **Off unless the firewall file says `ipv6 an`**: no socket (`EAFNOSUPPORT`), no address, no frame is
//! looked at. On, the rules are those of IPv4 – namespaces, barrier, service without network, firewall – each
//! has its IPv6 side, because the address type [`Ip`] leaves no caller without an answer.
//!
//! Lock order: [`IFS`] is taken last and released before a frame goes to a card (`NET`).

use crate::driver::NET;
use crate::karten::Cards;
use crate::net::eth;
use crate::socket;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_firewall::Ip;
use ultar_ip6::addr::{self, V6};
use ultar_ip6::dhcp6::{CLIENT_PORT, SERVER_PORT};
use ultar_ip6::iface::{self, Given, Iface, Way};
use ultar_ip6::packet::{self, Head};
pub use ultar_ip6::ETHERTYPE;
use ultar_ip6::{HEADER, ICMP6, MIN_MTU};

/// IPv6 and TCP header without options.
pub const TCP_HEADERS: u32 = 60;
/// Largest segment announced (Ethernet MTU 1500).
pub const MSS: u32 = 1500 - TCP_HEADERS;
/// How long a packet waits for the address of its neighbour, in ms.
const KEEP: u64 = 3_000;

static ON: AtomicBool = AtomicBool::new(false);
static IFS: Mutex<Vec<Iface>> = Mutex::new(Vec::new());
static LAST_TICK: AtomicU64 = AtomicU64::new(0);

/// Whether IPv6 is switched on.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The line `ipv6 an|aus` of the firewall rules. Off, every address is given up at once.
pub fn switch(on: bool) {
    if ON.swap(on, Ordering::Relaxed) != on {
        crate::kprintln!("[ipv6] {}", if on { "an" } else { "aus" });
    }
    if !on {
        IFS.lock().iter_mut().for_each(Iface::stop);
    }
}

fn now() -> u64 {
    crate::arch::uptime_ms()
}

fn random() -> u64 {
    crate::arch::zufall()
}

/// Sends what interface `n` wants to say.
fn say(n: usize, mac: [u8; 6], out: Vec<([u8; 6], Vec<u8>)>) {
    for (to, p) in out {
        let _ = crate::net::send_on(n, &eth(to, mac, ETHERTYPE, &p));
    }
}

/// Looks at every card: link up or down, times of the addresses (at most every 100 ms).
pub fn tick() {
    let now = now();
    let last = LAST_TICK.load(Ordering::Relaxed);
    if !on() || now.saturating_sub(last) < 100 || LAST_TICK.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let cards: Vec<(bool, bool, [u8; 6])> = NET.lock().iter().map(|d| (d.link().unwrap_or(true) && !d.detached(), d.tunnel(), d.mac())).collect();
    for (n, (link, tunnel, mac)) in cards.into_iter().enumerate() {
        let out = with(n, |i| {
            // (a tunnel begins when it is told what it carries)
            let link = link && tunnel == i.tunnel().is_some();
            if i.running() && (!link || !i.has_mac(mac)) {
                i.stop();
            }
            if link && !i.running() {
                i.start(mac, now, &mut random);
            }
            i.tick(now, &mut random);
            i.take_out()
        });
        say(n, mac, out);
    }
}

/// Runs `f` on interface `n`, which begins its life here.
fn with<R>(n: usize, f: impl FnOnce(&mut Iface) -> R) -> R {
    let mut ifs = IFS.lock();
    while ifs.len() <= n {
        ifs.push(Iface::default());
    }
    f(&mut ifs[n])
}

/// A write to `/sys/class/net/<if>/ultar_ipv6` (`iface::setting`): a fixed address, or what the
/// network says. Kept while IPv6 is off and when the cable is out; the network service sets it
/// again after a start.
pub fn control(n: usize, line: &str) -> Result<(), ()> {
    let (tunnel, mac) = NET.lock().get(n).map(|d| (d.tunnel(), d.mac())).ok_or(())?;
    if tunnel {
        return carry(n, mac, line);
    }
    let given = iface::setting(line).ok_or(())?.map(Given::Fixed);
    crate::heap::kernel(|| with(n, |i| i.give(given, now(), &mut random)));
    tick();
    Ok(())
}

/// The same for a tunnel (`iface::tunnel`): its address and the networks behind it, in force at
/// once – nobody else can have the address. A tunnel that takes less than 1280 bytes carries no
/// IPv6 (RFC 8200 §5).
fn carry(n: usize, mac: [u8; 6], line: &str) -> Result<(), ()> {
    let t = iface::tunnel(line).ok_or(())?;
    if t.is_some() {
        if crate::net::mtu(n) < MIN_MTU {
            return Err(());
        }
        if let Some(d) = NET.lock().get_mut(n) {
            d.set_up();
        }
    }
    crate::heap::kernel(|| {
        with(n, |i| {
            i.stop();
            i.give(t.map(Given::Tunnel), now(), &mut random);
            if on() && i.tunnel().is_some() {
                i.start(mac, now(), &mut random);
            }
        })
    });
    Ok(())
}

/// The tunnel `n` is gone, and what it carried with it; or another card has place `n`, without what the one before had.
pub fn forget(n: usize) {
    with(n, |i| *i = Iface::default());
}

/// One received frame of type [`ETHERTYPE`]; `nic`: the card it came from (`None`: the loopback of
/// namespace `ns`, its addresses carry their zone already).
pub fn input(ns: u64, nic: Option<usize>, f: &[u8]) {
    // (the guests of a hotspot have IPv4: none of them is a router to this device)
    let guest = nic.is_some_and(crate::karten::guests);
    let Some(p) = f.get(14..).filter(|_| on() && !guest) else { return };
    let Some(h) = packet::parse(p) else { return };
    let body = &p[h.body..h.end];
    let Some(n) = nic else { return deliver(ns, None, &h, body) };
    if h.proto == ICMP6 && matches!(body.first(), Some(130..=137)) {
        return discovery(n, &h, body, f);
    }
    // an answer to the kernel's own DHCPv6 client: like the one of IPv4 before the firewall is
    // asked
    if h.proto == 17 && body.get(..4) == Some(&PORTS[..]) {
        return served(n, &h, body);
    }
    let h = Head { src: addr::zoned(h.src, n), dst: addr::zoned(h.dst, n), ..h };
    // a program hears a group only over UDP (mDNS); a segment or an echo to one is no use to anybody
    let for_me = own(h.dst) || addr::is_multicast(h.dst) && h.proto == 17;
    if !for_me || !crate::firewall::von_karte6(h.src, h.dst) {
        return;
    }
    deliver(ns, nic, &h, body);
}

/// From a DHCPv6 server to the client.
const PORTS: [u8; 4] = [(SERVER_PORT >> 8) as u8, SERVER_PORT as u8, (CLIENT_PORT >> 8) as u8, CLIENT_PORT as u8];

/// A datagram for the DHCPv6 client of card `n`.
fn served(n: usize, h: &Head, body: &[u8]) {
    match ultar_tcp::checksum::udp6(h.src, h.dst, body) {
        Some(u) => with(n, |i| i.served(h, &u[8..], now(), &mut random)),
        None => crate::firewall::beschaedigt(),
    }
}

/// Neighbour discovery and multicast queries on card `n`.
fn discovery(n: usize, h: &Head, m: &[u8], f: &[u8]) {
    let Some(from) = crate::le::arr::<6>(f, 6) else { return };
    let Some(mac) = NET.lock().get(n).map(|d| d.mac()) else { return };
    let out = {
        let mut ifs = IFS.lock();
        let Some(i) = ifs.get_mut(n) else { return };
        i.input(h, m, from, now(), &mut random);
        i.take_out()
    };
    say(n, mac, out);
}

fn deliver(ns: u64, nic: Option<usize>, h: &Head, body: &[u8]) {
    let (src, dst) = (Ip::V6(h.src), Ip::V6(h.dst));
    if h.proto != ICMP6 {
        return socket::transport_in(ns, nic, src, dst, h.proto, body);
    }
    if body.len() < 8 || packet::sum(addr::unzoned(h.src), addr::unzoned(h.dst), ICMP6, body) != 0xffff {
        return crate::firewall::beschaedigt();
    }
    match (body[0], body[1]) {
        (128, 0) if src.is_loopback() || crate::firewall::ping_erlaubt(nic) => {
            let mut answer = body.to_vec();
            answer[0] = 129;
            socket::send_ip_from(ns, dst, src, ICMP6, &answer);
        }
        (129, 0) => socket::icmp_reply(ns, src, body, body),
        (2, 0) if nic.is_some() => {
            if let Some(t) = packet::too_big(body) {
                socket::too_big(&t);
            }
        }
        _ => {}
    }
}

/// A packet between two addresses of the kernel (with zone), the checksum of UDP and ICMPv6 written.
pub fn packet(src: V6, dst: V6, proto: u8, body: &[u8]) -> Vec<u8> {
    let (s, d) = (addr::unzoned(src), addr::unzoned(dst));
    let mut body = Vec::from(body);
    match proto {
        17 => ultar_tcp::checksum::seal_udp6(s, d, &mut body),
        ICMP6 => packet::seal(s, d, &mut body),
        _ => {}
    }
    packet::build(src, dst, proto, 64, &body)
}

/// Sends a packet that waited for `age` ms; `true`: it waits on (its neighbour is being asked for, or the
/// card's send ring is full – `full` keeps those cards for this round). `cards`: what the sender may use.
pub fn send(p: &[u8], age: u64, full: &mut Vec<usize>, cards: Cards) -> bool {
    let (Some(src), Some(dst)) = (crate::le::arr::<16>(p, 8), crate::le::arr::<16>(p, 24)) else { return false };
    let Some(n) = card(src, dst, cards) else { return false };
    let Some(mac) = NET.lock().get(n).map(|d| d.mac()) else { return false };
    let (s, d) = (addr::unzoned(src), addr::unzoned(dst));
    let (way, hops, out) = {
        let mut ifs = IFS.lock();
        let Some(i) = ifs.get_mut(n) else { return false };
        (i.way(s, d, now()), i.hops(), i.take_out())
    };
    say(n, mac, out);
    let to = match way {
        Way::To(to) => to,
        Way::Wait => return age < KEEP,
        Way::No => return false,
    };
    let mut p = Vec::from(p);
    p[7] = if addr::is_multicast(d) { 255 } else { hops };
    p[8..24].copy_from_slice(&s);
    p[24..HEADER].copy_from_slice(&d);
    if !full.contains(&n) {
        if crate::net::send_on(n, &eth(to, mac, ETHERTYPE, &p)).is_ok() || !crate::net::tx_full(n) {
            return false;
        }
        full.push(n);
    }
    age < 1000
}

/// The card a packet from `src` to `dst` leaves through: the one in the zone; the one `src` belongs to
/// while it reaches `dst`; else the one that knows `dst` best (on its link or behind the tunnel, the
/// longest prefix), then the smallest metric. To the server of the VPN never the tunnel: its own
/// packets would go round in a circle.
/// `cards`: what the sender may use.
fn card(src: V6, dst: V6, cards: Cards) -> Option<usize> {
    if addr::has_zone(dst) {
        return addr::zone(dst).filter(|n| cards.has(*n));
    }
    let not = crate::vpn::tunnel().filter(|_| crate::vpn::server() == Some(Ip::V6(dst)));
    let ifs = IFS.lock();
    // (`internet aus`: the routers of this network are no way out)
    let to = |n: usize, i: &Iface| if crate::karten::local(n) { i.running() && i.on_link(dst) } else { i.reaches(dst) };
    let usable = |n: usize, i: &Iface| Some(n) != not && cards.has(n) && to(n, i);
    let reach = || ifs.iter().enumerate().filter(|(n, i)| usable(*n, i) && (!i.is_own(src) || !addr::is_link_local(src)));
    let mine = reach().find(|(_, i)| i.is_own(src)).map(|(n, _)| n);
    mine.or_else(|| {
        let from = reach().filter(|(_, i)| i.source(dst, now()).is_some());
        from.min_by_key(|(n, i)| (i.on_link_by(dst).map_or(u8::MAX, |len| 128 - len), crate::dhcp::metric(*n))).map(|(n, _)| n)
    })
}

/// The card for a packet from `src` (`ANY`: not decided) to `dst`, and whether `dst` is its
/// neighbour (`vpn.rs`).
pub fn leaves(src: V6, dst: V6) -> Option<(usize, bool)> {
    let n = card(src, dst, Cards::ALL)?;
    Some((n, IFS.lock().get(n)?.on_link(addr::unzoned(dst))))
}

/// The address packets to `dst` start from; `None`: no way there.
pub fn source(dst: V6, cards: Cards) -> Option<V6> {
    let n = card(addr::ANY, dst, cards)?;
    let ifs = IFS.lock();
    let i = ifs.get(n)?;
    // to one of this device's own addresses: from itself
    let d = addr::unzoned(dst);
    if i.is_own(d) {
        return Some(dst);
    }
    i.source(d, now()).map(|s| addr::zoned(s, n))
}

/// Whether `ip` (with zone) is an address in use of one of the cards.
pub fn own(ip: V6) -> bool {
    let (zone, a) = (addr::zone(ip), addr::unzoned(ip));
    IFS.lock().iter().enumerate().any(|(n, i)| i.is_own(a) && (!addr::has_zone(a) || zone == Some(n)))
}

/// The card that has it.
pub fn card_of(ip: V6) -> Option<usize> {
    addr::zone(ip).or_else(|| IFS.lock().iter().position(|i| i.is_own(ip)))
}

/// All of them.
pub fn all_own() -> Vec<V6> {
    IFS.lock().iter().enumerate().flat_map(|(n, i)| i.own().into_iter().map(move |a| addr::zoned(a, n))).collect()
}

/// Whether `ip` is in the network around this device: only from there an opened port is reachable.
/// (Behind a tunnel nobody is near: with a full one that would be everybody.)
pub fn near(ip: V6) -> bool {
    let on_link = |i: &Iface| i.tunnel().is_none() && i.on_link(ip);
    addr::is_link_local(ip) || addr::is_ula(ip) || IFS.lock().iter().any(on_link)
}

/// Whether `ip` is one of the name servers the network or the person named.
pub fn is_dns(ip: V6) -> bool {
    IFS.lock().iter().enumerate().any(|(n, i)| i.dns().any(|d| addr::zoned(d, n) == ip))
}

/// MTU of the way to `dst`, as far as the own link goes.
pub fn mtu(dst: V6) -> u32 {
    let of = |n: usize| {
        let ifs = IFS.lock();
        let i = ifs.get(n)?;
        Some(if i.tunnel().is_some() { crate::net::mtu(n).max(MIN_MTU) } else { i.mtu() })
    };
    card(addr::ANY, dst, Cards::ALL).and_then(of).unwrap_or(MIN_MTU)
}

/// Largest datagram to `dst`.
pub fn room(dst: V6) -> usize {
    if dst == addr::LOOPBACK || own(dst) {
        return usize::MAX;
    }
    mtu(dst) as usize - HEADER - 8
}

/// The addresses of card `n` for `ip addr` (with their prefix length and whether they are link-local).
pub fn addresses(n: usize) -> Vec<(V6, u8, bool)> {
    IFS.lock().get(n).map(|i| i.listed().into_iter().map(|(a, len)| (a, len, addr::is_link_local(a))).collect()).unwrap_or_default()
}

/// The routes: destination, length, router (`::`: on the link), card.
pub fn routes() -> Vec<(V6, u8, V6, usize)> {
    let mut v = Vec::new();
    for (n, i) in IFS.lock().iter().enumerate() {
        v.extend(i.prefixes().map(|(p, len)| (p, len, addr::ANY, n)));
        if !crate::karten::local(n) {
            v.extend(i.routers(now()).into_iter().map(|r| (addr::ANY, 0, r, n)));
        }
    }
    v
}

/// `/sys/class/net/<if>/ultar_ipv6`.
pub fn text(n: usize) -> String {
    IFS.lock().get(n).filter(|_| on()).map_or_else(|| String::from("state=off\n"), |i| i.text(now()))
}
