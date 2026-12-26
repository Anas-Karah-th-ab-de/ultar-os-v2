//! The VPN lock and the VPN's own way out (OFFEN-PLAN 8.5, `docs/archiv/integration/vpn-sperre.md`): what may leave
//! while a tunnel is to carry everything. The rules are `ultar_firewall::vpn`; here they meet the routes.
//!
//! Checked twice: when a program opens a connection or sends a datagram (it learns `ENETUNREACH` at once),
//! and for every packet that leaves (`socket::flush_queue`) – a connection from before the lock, an answer of
//! the kernel itself. The state belongs to the kernel: it outlives the service that set it.
//!
//! And the device's sleep: that the lock was on is kept in a firmware variable. With it there the
//! next start begins with [`Vpn::START`] - nothing leaves for elsewhere before the network service
//! has spoken, whatever starts earlier (finding N-3).

use crate::efi::{self, Guid, VOM_INSTALLER};
use crate::karten::Cards;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;
use ultar_firewall::vpn::{Vpn, Weg};
use ultar_firewall::Ip;
use ultar_ip6::addr;

static STATE: Mutex<Vpn> = Mutex::new(Vpn::AUS);
/// Whether anything is locked, and whether a server is named: most packets ask only these two.
static LOCKED: AtomicBool = AtomicBool::new(false);
static SERVER: AtomicBool = AtomicBool::new(false);
/// The interface of the tunnel (`usize::MAX`: none), set by svcdev/tun.rs.
static TUNNEL: AtomicUsize = AtomicUsize::new(usize::MAX);
/// What the lock held back.
static HELD: AtomicU64 = AtomicU64::new(0);
/// The firmware variable that is there while the lock is on (one byte).
const NAME: &str = "UltarVpnSperre";
const GUID: Guid = Guid(0x3c0f_6b52, 0x8d1e, 0x4a77, [0x9b, 0x24, 0x5e, 0x61, 0xd3, 0x07, 0xca, 0x18]);
/// Whether it is there.
static KEPT: AtomicBool = AtomicBool::new(false);

/// The interface of the tunnel.
pub fn tunnel() -> Option<usize> {
    Some(TUNNEL.load(Ordering::Relaxed)).filter(|n| *n != usize::MAX)
}

/// The tunnel came (`Some`) or went.
pub fn set_tunnel(nic: Option<usize>) {
    TUNNEL.store(nic.unwrap_or(usize::MAX), Ordering::Relaxed);
}

/// Whether no way to `ip` leads through the tunnel: its server, and the name server its service asks for that one.
pub fn around(ip: Ip) -> bool {
    SERVER.load(Ordering::Relaxed) && STATE.lock().vorbei(ip)
}

/// Firmware phase of the start, before anything can send: the lock was on when the device went off,
/// so it is on again. So it is when the firmware cannot say (an error other than "no such
/// variable").
// SAFETY: (caller) `st` is the system table the firmware passed, boot services not yet left.
pub unsafe fn firmware_phase(st: *mut efi::SystemTable) {
    // (an installation medium neither follows nor changes what the installed system keeps)
    if VOM_INSTALLER.load(Ordering::Relaxed) || efi::read_variable((*st).runtime, NAME, &GUID, &mut [0; 4]) == Err(efi::NOT_FOUND) {
        return;
    }
    KEPT.store(true, Ordering::Relaxed);
    *STATE.lock() = Vpn::START;
    LOCKED.store(true, Ordering::Relaxed);
}

/// One line in the start log when the lock is on from the start.
pub fn melden() {
    if LOCKED.load(Ordering::Relaxed) {
        crate::kprintln!("[vpn] Sperre an wie beim Ausschalten - nichts geht hinaus, bis der Netzdienst spricht");
    }
}

/// The firmware keeps for the next start whether the lock is on. Written only when that changes.
fn keep(on: bool) {
    if KEPT.load(Ordering::Relaxed) == on || VOM_INSTALLER.load(Ordering::Relaxed) {
        return;
    }
    let data: &[u8] = if on { &[1] } else { &[] }; // an empty one is deleted (UEFI 2.10 §8.2.3)
    // SAFETY: a runtime call through `laufzeit` (kernel page table, interrupts off) with a valid
    // name, GUID and buffer.
    if unsafe { crate::panik::laufzeit(|rt| efi::set_variable(rt, NAME, &GUID, data)) } == Some(true) {
        KEPT.store(on, Ordering::Relaxed);
    } else {
        crate::kprintln!("[vpn] Sperre nicht fuer den naechsten Start gemerkt (die Firmware nahm die Variable nicht)");
    }
}

/// A write to `/sys/kernel/ultar/vpn`.
pub fn control(line: &str) -> Result<(), ()> {
    let (old, new) = {
        let mut s = STATE.lock();
        let new = s.nach(line).map_err(|_| ())?;
        (core::mem::replace(&mut *s, new), new)
    };
    LOCKED.store(new.sperrt(), Ordering::Relaxed);
    SERVER.store(new.umwege(), Ordering::Relaxed);
    keep(new.sperrt());
    if old.sperrt() != new.sperrt() {
        // (no address: where the person's VPN is, is theirs)
        crate::kprintln!("[vpn] Sperre {}", if new.sperrt() { "an - nichts geht am Tunnel vorbei" } else { "aus" });
    }
    Ok(())
}

/// The state, how much was held back, and whether the next start begins locked.
pub fn text() -> String {
    let s = *STATE.lock();
    let kept = if KEPT.load(Ordering::Relaxed) { "ja" } else { "nein" };
    alloc::format!("{}\nangehalten {}\ngemerkt {kept}\n", s.text(), HELD.load(Ordering::Relaxed))
}

/// Which way a packet to `ip` takes; `from`: its sender, if it has one already. A connection stays on the card
/// its address belongs to (`route::lookup_from`, `ip6::leaves`): one from before the tunnel goes on around it.
fn way(from: Option<Ip>, ip: Ip) -> Weg {
    // the interface, and whether the other side is on its link
    let hop = match (ip, from) {
        (Ip::V4(a), _) if a == [255; 4] || a[0] & 0xf0 == 224 => return Weg::Nah,
        (Ip::V6(a), _) if addr::is_multicast(a) => return Weg::Nah,
        (Ip::V4(a), Some(Ip::V4(f))) => crate::route::lookup_from(f, a, Cards::ALL).map(|h| (h.nic, h.via == a)),
        (Ip::V4(a), _) => crate::route::lookup(a).map(|h| (h.nic, h.via == a)),
        (Ip::V6(a), Some(Ip::V6(f))) => crate::ip6::leaves(f, a),
        (Ip::V6(a), _) => crate::ip6::leaves(addr::ANY, a),
    };
    match hop {
        Some((n, _)) if Some(n) == tunnel() => Weg::Tunnel,
        Some((_, true)) => Weg::Nah,
        _ => Weg::Fern,
    }
}

/// May a new packet of `proto` go to `ip`:`port`? `own`: the port it leaves from (0: none, or not known).
pub fn allows(proto: u8, ip: Ip, port: u16, own: u16) -> bool {
    check(proto, None, (ip, port), own)
}

fn check(proto: u8, from: Option<Ip>, (ip, port): (Ip, u16), own: u16) -> bool {
    if !LOCKED.load(Ordering::Relaxed) || ip.is_loopback() || crate::socket::own(ip) {
        return true;
    }
    let way = way(from, ip);
    let yes = STATE.lock().erlaubt(way, proto, (ip, port), own);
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
    let port = |at: usize| match (proto, crate::le::arr::<2>(p, at)) {
        (6 | 17, Some(b)) => u16::from_be_bytes(b),
        _ => 0,
    };
    let from = if to.is_v6() { crate::le::arr(p, 8).map(Ip::V6) } else { crate::le::arr(p, 12).map(Ip::V4) };
    check(proto, from, (to, port(ports + 2)), port(ports))
}
