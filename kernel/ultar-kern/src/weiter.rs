//! This device's way out for the devices behind one of its cards (OFFEN-PLAN 8.1,
//! `docs/archiv/integration/netz-ton-mehrfach.md` N7): a hotspot, or a cable the person shares the internet
//! over. The addresses and ports are translated in `ultar-nat`; here are the ways.
//!
//! `teilen an|lan` to `/sys/class/net/<if>/ultar_ipv4` makes a card one with guests
//! ([`karten::set_share`]). What comes in over it
//! * is dropped when its sender is not one of that card's network,
//! * is for this device (its own addresses, a broadcast, a group): goes on to the sockets, where such a
//!   card is closed but for the ports it takes (`karte <name> nimmt …`: addresses and names),
//! * goes on to the internet otherwise, by the rules of an app that has the internet only
//!   ([`NetView::may_reach`]): not to this device's other networks unless the person said so (`lan`),
//!   not past what is blocked for this device's own programs (`sperre …`) and not past the VPN.
//!
//! From outside only the answers come in ([`Nat::back`]). IPv4 only: over IPv6 the guests get no
//! address, and nothing is taken from them. A datagram in pieces does not go on (nothing here puts
//! them together); whoever sends one too long for the way out is told.

use crate::isolation::net::{Device, Guard, NetView};
use crate::karten::{self, Cards, Share};
use crate::route::{self, Hop};
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_firewall::{Ip, Kopf, TCP, UDP};
use ultar_nat::{packet, Error, Nat, PORTS, TIME_EXCEEDED, V4};

static NAT: Mutex<Nat> = Mutex::new(Nat::new());
/// Packets that went out, that came back, and that were dropped.
static OUT: AtomicU64 = AtomicU64::new(0);
static BACK: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
/// The second the messages of are counted, and how many it has had.
static TOLD: Mutex<(u64, u32)> = Mutex::new((0, 0));
/// Most messages to guests in a second (every one costs a packet nobody asked for).
const MOST_TOLD: u32 = 50;
/// When the table was looked through last (ms).
static TIDIED: AtomicU64 = AtomicU64::new(0);

/// ICMP "network unreachable" and "fragmentation needed".
const NO_WAY: (u8, u8) = (3, 0);
const TOO_BIG: (u8, u8) = (3, 4);
/// Headers of IPv4 and TCP without options.
const HEADERS: u32 = 40;

fn drop_it() -> bool {
    DROPPED.fetch_add(1, Ordering::Relaxed);
    false
}

fn now() -> u64 {
    crate::arch::uptime_ms()
}

/// Port `p` goes to.
fn port_to(h: &Kopf, p: &[u8]) -> u16 {
    match h.proto {
        TCP | UDP => crate::le::arr(p, h.inhalt + 2).map_or(0, u16::from_be_bytes),
        _ => 0,
    }
}

/// Whether the packet `p` with the header `h` that came in over card `n` is one for this device
/// itself. One for a guest and one of a guest for somebody else go on from here; a forged one and
/// one that may not go on end here.
pub fn for_us(n: usize, h: &Kopf, p: &[u8]) -> bool {
    let (from, to) = (h.quelle, h.ziel);
    if !karten::guests(n) {
        // what is for somebody else is nothing this device answers (before 25.12.2026 it did); a card
        // without an address takes what comes
        let ours = || route::own(to) || to[0] >= 224 || route::broadcast(to) || crate::dhcp::if_config(n).is_none();
        let shared = || karten::inside() != Cards::NONE;
        return crate::firewall::von_karte(from, to) && ours() && !(shared() && route::own(to) && back(n, p));
    }
    // who has no address yet asks for one: the only packet with nobody as its sender
    if from == [0; 4] && to == [255; 4] && h.proto == UDP && port_to(h, p) == 67 {
        return true;
    }
    let Some(card) = crate::dhcp::if_config(n) else { return drop_it() };
    if !crate::firewall::von_karte(from, to) || !crate::net::same_net(card, from) || route::broadcast(from) {
        return drop_it();
    }
    if route::own(to) || to == [255; 4] || to[0] & 0xf0 == 224 || route::broadcast(to) {
        return true;
    }
    if out(n, card.ip, h, p).is_some() {
        OUT.fetch_add(1, Ordering::Relaxed);
    } else {
        drop_it();
    }
    false
}

/// Whether a guest behind card `n` may send to `to`.
fn allowed(n: usize, proto: u8, to: V4, port: u16) -> bool {
    let guard = if karten::share(n) == Share::Lan { Guard::Lan } else { Guard::Internet };
    // (names are asked of this device: the network's own servers are part of that network)
    let dev = Device { dns: [[0; 4]; 2], ..crate::socket::device() };
    let guest = NetView { ns: u64::MAX, guard };
    let another = crate::dhcp::configs().iter().any(|c| karten::guests(c.0) && crate::net::same_net(c.1, to));
    !another && guest.may_reach(Ip::V4(to), port, &dev).is_ok() && crate::firewall::ausgehend_erlaubt(proto, Ip::V4(to), port) && crate::vpn::allows(proto, Ip::V4(to), port, 0)
}

/// The packet `p` of a guest behind card `n` (this device is `mine` there) goes out translated.
fn out(n: usize, mine: V4, h: &Kopf, p: &[u8]) -> Option<()> {
    let to = h.ziel;
    if !allowed(n, h.proto, to, port_to(h, p)) {
        return None;
    }
    let outside = karten::outside();
    // a conversation stays on the card it began on, as long as that one has a way there
    let same = |a: V4| route::lookup_from(a, to, outside).filter(|w: &Hop| w.cfg.ip == a);
    let mut nat = NAT.lock();
    let before = nat.leaves_with(p);
    let way = before.and_then(same).or_else(|| {
        nat.forget(p);
        route::lookup_over(to, outside)
    });
    let Some(way) = way else { return tell(mine, p, NO_WAY, 0) };
    let mtu = crate::net::mtu(way.nic).min(crate::net::mtu(n));
    if p.len() > mtu as usize {
        return tell(mine, p, TOO_BIG, mtu as u16);
    }
    let mut q = p.to_vec();
    match nat.out(&mut q, (way.cfg.ip, (mtu - HEADERS) as u16), now(), &mut port) {
        Ok(()) => crate::socket::forward(to, q, outside),
        Err(Error::Old) => return tell(mine, p, TIME_EXCEEDED, 0),
        Err(Error::Odd | Error::Full) => return None,
    }
    Some(())
}

/// A number for a new flow's port, at random: one that no socket of this device has.
fn port() -> u16 {
    let any = || crate::arch::zufall() as u16;
    let free = |r: &u16| !crate::socket::has_port(PORTS.start + r % (PORTS.end - PORTS.start));
    (0..16).map(|_| any()).find(free).unwrap_or_else(any)
}

/// The guest that sent `p` is told by this device (`mine`) why it does not go on; `None`, as nothing
/// went out.
fn tell(mine: V4, p: &[u8], what: (u8, u8), mtu: u16) -> Option<()> {
    let second = now() / 1000;
    let mut told = TOLD.lock();
    if told.0 != second {
        *told = (second, 0);
    }
    told.1 += 1;
    if told.1 <= MOST_TOLD {
        let to = crate::le::arr(p, 12)?;
        crate::socket::forward(to, packet::message(p, mine, what, mtu)?, karten::inside());
    }
    None
}

/// Whether the packet `p` to an address of this device, in over card `n`, answers a guest: it is on
/// its way to that one now.
fn back(n: usize, p: &[u8]) -> bool {
    let mut nat = NAT.lock();
    if nat.is_empty() {
        return false;
    }
    let mut q = p.to_vec();
    match nat.back(&mut q, (crate::net::mtu(n) - HEADERS) as u16, now()) {
        Ok(Some(guest)) => {
            BACK.fetch_add(1, Ordering::Relaxed);
            crate::socket::forward(guest, q, karten::inside());
            true
        }
        Ok(None) => false,
        Err(_) => !drop_it(),
    }
}

/// Once a second: what is over, and what left with an address that is gone, is forgotten.
pub fn tick() {
    let (now, last) = (now(), TIDIED.load(Ordering::Relaxed));
    if now.saturating_sub(last) >= 1000 && !NAT.lock().is_empty() {
        TIDIED.store(now, Ordering::Relaxed);
        let mine: alloc::vec::Vec<V4> = crate::dhcp::configs().iter().map(|c| c.1.ip).collect();
        NAT.lock().tidy(now, |a| mine.contains(&a));
    }
}

/// `teilen aus|an|lan` for card `n`.
pub fn control(n: usize, word: Option<&str>) -> Result<(), &'static str> {
    let share = [Share::No, Share::Internet, Share::Lan].into_iter().find(|s| Some(s.word()) == word);
    if !karten::set_share(n, share.ok_or("teilen aus|an|lan")?) {
        return Err("too many cards");
    }
    if karten::inside() == Cards::NONE {
        NAT.lock().clear();
    }
    // (such a card is never the one that carries the internet)
    crate::dhcp::settle_active();
    Ok(())
}

/// The lines about it in `ultar_ipv4` of card `n`.
pub fn text(n: usize) -> String {
    let share = karten::share(n);
    let mut t = alloc::format!("teilen={}\n", share.word());
    if share != Share::No {
        let count = |c: &AtomicU64| c.load(Ordering::Relaxed);
        t += &alloc::format!("gaeste_verbindungen={}\ngaeste_hinaus={}\ngaeste_zurueck={}\ngaeste_verworfen={}\n", NAT.lock().len(), count(&OUT), count(&BACK), count(&DROPPED));
    }
    t
}
