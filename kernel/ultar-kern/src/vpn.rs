//! The VPN lock and the VPN's own way out (OFFEN-PLAN 8.5, `docs/archiv/integration/vpn-sperre.md`): what may leave
//! while a tunnel is to carry everything. The rules are `ultar_firewall::vpn`; here they meet the routes.
//!
//! Checked twice: when a program opens a connection or sends a datagram (it learns `ENETUNREACH` at once),
//! and for every packet that leaves (`socket::flush_queue`) – a connection from before the lock, an answer of
//! the kernel itself. The state belongs to the kernel: it outlives the service that set it.

use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;
use ultar_firewall::vpn::{Vpn, Weg};
use ultar_firewall::Ip;

static STATE: Mutex<Vpn> = Mutex::new(Vpn::AUS);
/// Whether anything is locked, and whether a server is named: most packets ask only these two.
static LOCKED: AtomicBool = AtomicBool::new(false);
static SERVER: AtomicBool = AtomicBool::new(false);
/// The interface of the tunnel (`usize::MAX`: none), set by svcdev/tun.rs.
static TUNNEL: AtomicUsize = AtomicUsize::new(usize::MAX);
/// What the lock held back.
static HELD: AtomicU64 = AtomicU64::new(0);

/// The interface of the tunnel.
pub fn tunnel() -> Option<usize> {
    Some(TUNNEL.load(Ordering::Relaxed)).filter(|n| *n != usize::MAX)
}

/// The tunnel came (`Some`) or went.
pub fn set_tunnel(nic: Option<usize>) {
    TUNNEL.store(nic.unwrap_or(usize::MAX), Ordering::Relaxed);
}

/// Address of the VPN server: no way to it leads through the tunnel.
pub fn server() -> Option<[u8; 4]> {
    if !SERVER.load(Ordering::Relaxed) {
        return None;
    }
    STATE.lock().server()
}

/// A write to `/sys/kernel/ultar/vpn`.
pub fn control(line: &str) -> Result<(), ()> {
    let new = Vpn::lesen(line).map_err(|_| ())?;
    let old = core::mem::replace(&mut *STATE.lock(), new);
    LOCKED.store(new.sperrt(), Ordering::Relaxed);
    SERVER.store(new.server().is_some(), Ordering::Relaxed);
    if old.sperrt() != new.sperrt() {
        // (no address: where the person's VPN is, is theirs)
        crate::kprintln!("[vpn] Sperre {}", if new.sperrt() { "an - nichts geht am Tunnel vorbei" } else { "aus" });
    }
    Ok(())
}

/// The state and how much was held back.
pub fn text() -> String {
    let s = *STATE.lock();
    alloc::format!("{}\nangehalten {}\n", s.text(), HELD.load(Ordering::Relaxed))
}

/// Which way a packet to `ip` takes; `from`: its sender, if it has one already. A connection stays on the card
/// its address belongs to (`route::lookup_from`): one from before the tunnel goes on around it.
fn way(from: Option<[u8; 4]>, ip: Ip) -> Weg {
    let near = |yes: bool| if yes { Weg::Nah } else { Weg::Fern };
    match ip {
        Ip::V4(a) if a == [255; 4] || a[0] & 0xf0 == 224 => Weg::Nah,
        Ip::V4(a) => match from.map_or_else(|| crate::route::lookup(a), |f| crate::route::lookup_from(f, a)) {
            Some(h) if Some(h.nic) == tunnel() => Weg::Tunnel,
            Some(h) => near(h.via == a),
            None => Weg::Fern,
        },
        // the tunnel carries IPv4 only
        Ip::V6(a) => near(ultar_ip6::addr::is_multicast(a) || crate::ip6::near(a)),
    }
}

/// May a new packet of `proto` go to `ip`:`port`?
pub fn allows(proto: u8, ip: Ip, port: u16) -> bool {
    check(proto, None, ip, port)
}

fn check(proto: u8, from: Option<[u8; 4]>, ip: Ip, port: u16) -> bool {
    if !LOCKED.load(Ordering::Relaxed) || ip.is_loopback() || crate::socket::own(ip) {
        return true;
    }
    let way = way(from, ip);
    let yes = STATE.lock().erlaubt(way, proto, ip, port);
    if !yes {
        HELD.fetch_add(1, Ordering::Relaxed);
    }
    yes
}

/// The same for a finished packet (IPv4 or IPv6 header first).
pub fn allows_packet(to: Ip, p: &[u8]) -> bool {
    if !LOCKED.load(Ordering::Relaxed) {
        return true;
    }
    let (proto, ports) = if to.is_v6() { (p.get(6), 40) } else { (p.get(9), 20) };
    let proto = proto.copied().unwrap_or(0);
    let port = match (proto, crate::le::arr::<2>(p, ports + 2)) {
        (6 | 17, Some(b)) => u16::from_be_bytes(b),
        _ => 0,
    };
    let from = if to.is_v6() { None } else { crate::le::arr::<4>(p, 12) };
    check(proto, from, to, port)
}
