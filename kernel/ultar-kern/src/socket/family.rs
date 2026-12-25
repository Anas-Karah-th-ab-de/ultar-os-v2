//! What differs between `AF_INET` and `AF_INET6` sockets: socket addresses, binding, who takes whose
//! packets, segment sizes. Everything else in `socket.rs` works on [`Ip`] and knows no family.
//!
//! An IPv6 socket without `IPV6_V6ONLY` also speaks IPv4, with mapped addresses (`::ffff:a.b.c.d`).
//! [`parse_addr`] turns those into IPv4 addresses at the door, so barrier, firewall and routes
//! treat them as what they are.

use super::{names, own, path_mss, my_ip, resend_smaller, src_for, src_over, Icmp, Sock, Tcp, EADDRINUSE, MSS, SOCKS};
use crate::karten::Cards;
use crate::ip6;
use crate::isolation::net::NetView;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_firewall::Ip;
use ultar_ip6::addr;
use ultar_ip6::packet::TooBig;
use ultar_tcp::checksum;
use ultar_tcp::window as tcpwin;

const AF_INET: u16 = 2;
/// Smallest MTU believed for an IPv4 way (what every host takes, RFC 791).
const MIN_MTU4: u32 = 576;
const AF_INET6: u16 = 10;
const EACCES: i64 = 13;
const EBADF: i64 = 9;
const EINVAL: i64 = 22;
const EAFNOSUPPORT: i64 = 97;
const EADDRNOTAVAIL: i64 = 99;
const ENETUNREACH: i64 = 101;

/// The address and port in a program's `sockaddr_in` or `sockaddr_in6`.
pub fn parse_addr(b: &[u8]) -> Option<(Ip, u16)> {
    let family = u16::from_le_bytes([*b.first()?, *b.get(1)?]);
    let port = u16::from_be_bytes([*b.get(2)?, *b.get(3)?]);
    match family {
        AF_INET => Some((Ip::V4(crate::le::arr::<4>(b, 4)?), port)),
        AF_INET6 => {
            let a = crate::le::arr::<16>(b, 8)?;
            let scope = crate::le::arr::<4>(b, 24).map_or(0, u32::from_le_bytes);
            Some((scoped(a, scope)?, port))
        }
        _ => None,
    }
}

/// `a` with the interface a program named by its number (`sin6_scope_id`, `ifindex`: card + 2). A group
/// without one goes to the card with the default route; a link-local address without one stays
/// without (no way leads there: `ENETUNREACH`).
fn scoped(a: addr::V6, scope: u32) -> Option<Ip> {
    if !addr::has_zone(a) {
        return Some(Ip::from_mapped(a));
    }
    if a[2..4] != [0, 0] {
        return None; // the kernel's own mark: never from outside
    }
    let nic = match scope {
        0 if addr::is_multicast(a) => Some(crate::net::active_nic()),
        0 => None,
        s => Some(s.checked_sub(2)? as usize),
    };
    Some(Ip::V6(nic.filter(|n| *n < 0xffff).map_or(a, |n| addr::zoned(a, n))))
}

/// The `sockaddr` a program sees for `ip`:`port` on a socket of its family (`v6`: mapped IPv4).
pub fn make_addr(ip: Ip, port: u16, v6: bool) -> Vec<u8> {
    let mut b = alloc::vec![0u8; if v6 { 28 } else { 16 }];
    b[2..4].copy_from_slice(&port.to_be_bytes());
    if v6 {
        b[0..2].copy_from_slice(&AF_INET6.to_le_bytes());
        b[8..24].copy_from_slice(&ip.to_mapped());
        if let Ip::V6(a) = ip {
            let scope = addr::zone(a).map_or(0, |n| n as u32 + 2);
            b[24..28].copy_from_slice(&scope.to_le_bytes());
        }
    } else {
        b[0..2].copy_from_slice(&AF_INET.to_le_bytes());
        if let Ip::V4(a) = ip {
            b[4..8].copy_from_slice(&a);
        }
    }
    b
}

/// Whether socket `id` is an `AF_INET6` one.
pub fn is_v6(id: usize) -> bool {
    SOCKS.lock().get(&id).is_some_and(|s| s.v6)
}

/// `IPV6_V6ONLY` of socket `id`.
pub fn only_v6(id: usize) -> bool {
    SOCKS.lock().get(&id).is_some_and(|s| s.only_v6)
}

/// Sets `IPV6_V6ONLY`; `EINVAL` once the socket is bound (as Linux), 92 (`ENOPROTOOPT`) on an IPv4 one.
pub fn set_only_v6(id: usize, on: bool) -> i64 {
    let mut ss = SOCKS.lock();
    match ss.get_mut(&id) {
        Some(s) if !s.v6 => -92,
        Some(s) if s.lport != 0 => -EINVAL,
        Some(s) => {
            s.only_v6 = on;
            0
        }
        None => -EBADF,
    }
}

impl Sock {
    /// Whether this socket can speak with `ip` at all: its family, and for IPv6 a way there.
    pub(super) fn takes(&self, ip: Ip) -> Result<(), i64> {
        match ip {
            Ip::V6(_) if !self.v6 => Err(-EAFNOSUPPORT),
            Ip::V4(_) if self.v6 && (self.only_v6 || self.lip.is_v6() && !self.lip.is_any()) => Err(-ENETUNREACH),
            Ip::V6(_) if !self.lip.is_any() && !self.lip.is_v6() => Err(-ENETUNREACH),
            // said at once: a program then takes the IPv4 address of the same name
            Ip::V6(_) if src_for(ip).is_any() => Err(-ENETUNREACH),
            _ => Ok(()),
        }
    }

    /// Whether the address this socket is bound to takes a packet from `src` to `dst`: one bound to the
    /// loopback takes nothing from outside (a packet from this device's own address never came
    /// from a card, `firewall::von_karte`).
    pub(super) fn bound_for(&self, src: Ip, dst: Ip) -> bool {
        match (self.lip, dst) {
            // (the name service is nobody else by chance)
            (Ip::V4(l), Ip::V4(names::SERVICE)) => l == names::SERVICE,
            (Ip::V4(l), Ip::V4(d)) => crate::firewall::gebunden_fuer(l, d) || own(src),
            (Ip::V6(l), Ip::V6(d)) => crate::firewall::gebunden_fuer6(l, d),
            (Ip::V6(l), Ip::V4(_)) => l == addr::ANY && !self.only_v6,
            (Ip::V4(_), Ip::V6(_)) => false,
        }
    }

    /// The sender address of this socket's packets to `dst`: a connection keeps the one it started
    /// with (`lip`), whatever the default route does later. `cards`: what the socket may use.
    pub(super) fn source_to(&self, dst: Ip, cards: Cards) -> Ip {
        match (dst.is_loopback(), self.lip.is_loopback()) {
            (true, true) if self.lip.is_v6() == dst.is_v6() => self.lip,
            (true, _) => dst.loopback(),
            _ if self.lip.is_any() || self.lip.is_loopback() || self.lip.is_v6() != dst.is_v6() => src_over(dst, cards),
            _ => self.lip,
        }
    }

    /// The sender address of a datagram to `ip`:`port`, its namespace and the cards it may use. A
    /// socket bound to an address of this device sends from it.
    pub(super) fn datagram_from(&self, ip: Ip, port: u16) -> (Ip, (u64, Cards)) {
        let cards = self.cards();
        let from = match ip {
            _ if names::is(ip, port) => names::sender(self.app),
            Ip::V4(_) if !ip.is_loopback() && !own(self.lip) => src_over(ip, cards),
            _ => self.source_to(ip, cards),
        };
        (from, (self.ns_to(ip, port), cards))
    }

    /// Whether the cards this socket may use lead to `ip`; without a rule that is not asked here.
    /// Without any card there are no names either.
    pub(super) fn has_way(&self, ip: Ip, port: u16) -> bool {
        let cards = self.cards();
        let here = ip.is_loopback() || self.ns == crate::isolation::net::HOST && own(ip);
        match cards {
            Cards::ALL => true,
            Cards::NONE if names::is(ip, port) => false,
            _ => here || !src_over(ip, cards).is_any() || ip == Ip::V4([255; 4]),
        }
    }

    /// Whether this socket hears IPv4, and IPv6.
    fn hears(&self) -> (bool, bool) {
        (!self.v6 || !self.only_v6 && (self.lip.is_any() || !self.lip.is_v6()), self.v6 && self.lip.is_v6())
    }
}

/// Whether two sockets with these addresses can share a port: each has one of its own.
fn apart(a: Ip, b: Ip) -> bool {
    a != b && !a.is_any() && !b.is_any()
}

/// `bind`: the port is taken per namespace, protocol, family and address (one bound to every address has
/// it on all of them).
pub fn bind(id: usize, ip: Ip, port: u16) -> i64 {
    let caller = NetView::current();
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get(&id) else { return -EBADF };
    if ip.is_v6() && !s.v6 {
        return -EAFNOSUPPORT;
    }
    if s.v6 && s.only_v6 && !ip.is_v6() {
        return -EINVAL;
    }
    if let Err(e) = s.view(caller).may_bind(ip, port) {
        return e;
    }
    if matches!(ip, Ip::V6(a) if !ip.is_any() && !ip.is_loopback() && !addr::is_multicast(a) && !ip6::own(a)) {
        return -EADDRNOTAVAIL;
    }
    let (udp, icmp, ns, was) = (s.udp, s.icmp, s.ns, s.lip);
    if names::is(ip, port) && ns == crate::isolation::net::HOST && !crate::isolation::calls::holds(crate::isolation::rights::Rights::NET_ADMIN) {
        return -EACCES;
    }
    if let Some(s) = ss.get_mut(&id) {
        s.lip = ip;
    }
    let mine = ss.get(&id).map_or((false, false), |s| s.hears());
    let taken = |s: &Sock| {
        let other = s.hears();
        let same = s.udp == udp && s.icmp == icmp && s.lport == port && s.parent.is_none() && s.ns == ns;
        same && !apart(ip, s.lip) && (mine.0 && other.0 || mine.1 && other.1)
    };
    let in_use = port != 0 && ss.iter().any(|(k, s)| *k != id && taken(s));
    let Some(s) = ss.get_mut(&id) else { return -EBADF };
    if in_use {
        s.lip = was;
        return -EADDRINUSE;
    }
    s.lport = port;
    super::give_port(&mut ss, id);
    0
}

/// This end's address of a connection that came in to `dst`. (The loopback stays 127.x:
/// `/proc/net/tcp` pairs both ends.)
pub(super) fn local_end(dst: Ip) -> Ip {
    if dst.is_v6() || dst.is_loopback() || own(dst) {
        dst
    } else {
        Ip::V4(my_ip())
    }
}

/// The address an answer without a connection leaves from: the one that was asked over IPv6 (an
/// interface has several) and on the loopback (all of 127.0.0.0/8 is this device), else the one of
/// the way (`0.0.0.0`: looked up).
pub(super) fn answer_from(dst: Ip) -> Ip {
    if dst.is_v6() || dst.is_loopback() {
        dst
    } else {
        Ip::ANY4
    }
}

/// Largest segment to `ip`: what its SYN said, the MTU of the link, what was learned of the way.
pub(super) fn segment(ip: Ip, opts: &[u8]) -> u32 {
    let mss = tcpwin::send_mss(opts);
    match ip {
        Ip::V4(a) => path_mss(ip, mss.min(crate::route::mtu(a) - 40)),
        Ip::V6(_) if ip.is_loopback() => mss.min(MSS),
        Ip::V6(a) => path_mss(ip, mss.min(ip6::mtu(a) - ip6::TCP_HEADERS)),
    }
}

/// The segment size our SYN announces to `ip`: what the link of the way there takes.
pub(super) fn own_mss(ip: Ip) -> u32 {
    match ip {
        Ip::V4(a) => crate::route::mtu(a) - 40,
        Ip::V6(_) if ip.is_loopback() || own(ip) => ip6::MSS,
        Ip::V6(a) => ip6::mtu(a) - ip6::TCP_HEADERS,
    }
}

/// The undamaged UDP datagram at the start of `body` (`ultar_tcp::checksum`).
pub(super) fn datagram(src: Ip, dst: Ip, body: &[u8]) -> Option<&[u8]> {
    match (src, dst) {
        (Ip::V4(a), Ip::V4(b)) => checksum::udp(a, b, body),
        (a, b) => checksum::udp6(a.to_mapped(), b.to_mapped(), body),
    }
}

/// Whether a TCP segment is undamaged.
pub(super) fn segment_ok(src: Ip, dst: Ip, seg: &[u8]) -> bool {
    match (src, dst) {
        (Ip::V4(a), Ip::V4(b)) => checksum::tcp_ok(a, b, seg),
        (a, b) => checksum::tcp_ok(a.to_mapped(), b.to_mapped(), seg),
    }
}

/// Start value of the cookie for `src` under the secret `g`.
pub(super) fn cookie_start(g: u64, src: Ip) -> u64 {
    match src {
        Ip::V4(a) => g ^ (u32::from_be_bytes(a) as u64) << 32,
        Ip::V6(a) => a.chunks(8).fold(g, |x, w| {
            let w = w.iter().fold(0u64, |v, b| v << 8 | u64::from(*b));
            let x = (x ^ w).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            (x ^ (x >> 29)).wrapping_mul(0x94D0_49BB_1331_11EB) ^ g.rotate_left(17)
        }),
    }
}

/// A router says that a segment did not fit (every IPv4 packet of ours forbids taking it apart, over IPv6
/// nobody may). Anybody can send this message: it counts only for a connection of ours with exactly
/// these ends, for bytes that are on their way, and never below what every way carries.
pub fn too_big(t: &TooBig) {
    let (lip, rip) = (t.src, t.dst);
    let mss = match (rip, t.mtu) {
        (Ip::V6(_), mtu) => mtu.max(ultar_ip6::MIN_MTU) - ip6::TCP_HEADERS,
        // an old router names no size
        (Ip::V4(_), 0) => super::BLACKHOLE_MSS,
        (Ip::V4(_), mtu) => mtu.max(MIN_MTU4) - 40,
    };
    let mut ss = SOCKS.lock();
    let hit = ss.values_mut().find(|s| !s.udp && s.lip == lip && s.rip == rip && (s.lport, s.rport) == t.ports);
    let Some(s) = hit.filter(|s| matches!(s.st, Tcp::Established | Tcp::CloseWait | Tcp::FinWait | Tcp::LastAck)) else { return };
    let on_the_way = t.seq.wrapping_sub(s.snd_una) < s.snd_nxt.wrapping_sub(s.snd_una);
    if on_the_way && s.payload(mss) < s.smss {
        resend_smaller(s, mss);
    }
}

/// [`super::tcp_text`] for the `AF_INET6` sockets (`/proc/net/tcp6`).
pub fn tcp6_text(ns: u64) -> Option<String> {
    super::tcp_table(|k| k.v6 && k.ns == ns && k.icmp == Icmp::No, |ip| {
        ip.to_mapped().chunks(4).fold(String::new(), |t, w| t + &alloc::format!("{:08X}", u32::from_ne_bytes([w[0], w[1], w[2], w[3]])))
    })
}
