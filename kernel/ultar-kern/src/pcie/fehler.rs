//! PCI Express errors (AER, `ultar_pcie::aer`): every function reports what it notices to its root port, the kernel
//! reads it there, writes it down and helps – the driver starts its device again, or the link is reset and what is
//! behind it gets its configuration back (`zustand.rs`); a device that keeps failing or does not come back is let go
//! of like one that was pulled. Without a message of the port the kernel looks once a second.
//!
//! Where the firmware wants the errors first (table HEST, flag FIRMWARE_FIRST) they stay the firmware's.

use super::{steck, zustand, Raum, PORTS};
use crate::driver::DEVICES;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};
use ultar_pcie::aer::{self, reg, Act, Class, Counts};
use ultar_pcie::cap::{self, Cap, Kind, DEVCTL_REPORT, DEVSTA_ERRORS, EXT_AER};
use ultar_pcie::{Bdf, Cfg};

/// The firmware handles the errors itself.
static FIRMWARE: AtomicBool = AtomicBool::new(false);
/// What each function reported so far.
static SEEN: spin::Mutex<Vec<(Bdf, Counts)>> = spin::Mutex::new(Vec::new());

/// The firmware's table HEST says who handles the errors.
pub fn firmware_first(yes: bool) {
    FIRMWARE.store(yes, Ordering::Relaxed);
    if yes {
        crate::kprintln!("[pcie] fehlermeldungen bleiben bei der firmware (HEST: firmware first)");
    }
}

fn ours() -> bool {
    !FIRMWARE.load(Ordering::Relaxed) && crate::pci::ecam_available()
}

/// Every function of the machine reports its errors.
pub(super) fn reports_on() {
    let all: Vec<Bdf> = DEVICES.lock().iter().map(|b| Bdf::new(b.dev.bus, b.dev.dev, b.dev.func)).collect();
    all.into_iter().for_each(report_on);
}

/// The function `at` reports corrected, uncorrected and fatal errors (not unsupported requests: looking for devices
/// makes them); what stands there from the time before is cleared. A bridge passes on what is reported behind it.
pub(super) fn report_on(at: Bdf) {
    let c = &mut Raum;
    if !ours() {
        return;
    }
    let Some(p) = Cap::of(c, at) else { return };
    if let Some(a) = cap::find_ext(c, at, EXT_AER) {
        for r in [reg::UNCOR, reg::COR] {
            let old = c.read(at, a + r);
            c.write(at, a + r, old);
        }
    }
    p.acknowledge(c, cap::reg::DEVCTL, DEVSTA_ERRORS);
    p.control(c, cap::reg::DEVCTL, DEVCTL_REPORT, 0x7);
    if matches!(p.kind, Kind::RootPort | Kind::Upstream | Kind::Downstream | Kind::ToPci) {
        ultar_pcie::baum::pass_errors_on(c, at);
    }
}

/// The root port `p` collects errors: what it noted before is cleared, the machine-wide alarm of the firmware is off.
/// Its error registers (0: it has none, or the firmware keeps them).
pub(super) fn take_over(p: &Cap) -> u16 {
    let c = &mut Raum;
    let Some(a) = cap::find_ext(c, p.at, EXT_AER).filter(|_| ours()) else { return 0 };
    p.control(c, cap::reg::RTCTL, 0x7, 0);
    let old = c.read(p.at, a + reg::ROOT_STATUS);
    c.write(p.at, a + reg::ROOT_STATUS, old);
    a
}

/// The port sends its message for every error reported to it.
pub(super) fn messages_on(p: &Cap, a: u16) {
    if a != 0 {
        Raum.change(p.at, a + reg::ROOT_CMD, aer::ROOT_ALL, aer::ROOT_ALL);
    }
}

/// Devices may be pulled out of this port: its link going down is no error.
pub(super) fn expect_surprise(p: &Cap) {
    if let Some(a) = cap::find_ext(&mut Raum, p.at, EXT_AER).filter(|_| ours()) {
        Raum.change(p.at, a + reg::UNCOR_MASK, aer::SURPRISE_DOWN, aer::SURPRISE_DOWN);
    }
}

/// What the function `at` noted: the class, the bits, the head of the packet; cleared on the way.
fn take(at: Bdf, want: Class) -> Vec<(Class, u32, [u32; 4])> {
    let c = &mut Raum;
    let mut out = Vec::new();
    let Some(a) = cap::find_ext(c, at, EXT_AER) else { return out };
    let (uncor, mask, fatal, cor) = (c.read(at, a + reg::UNCOR), c.read(at, a + reg::UNCOR_MASK), c.read(at, a + reg::UNCOR_FATAL), c.read(at, a + reg::COR));
    let head = core::array::from_fn(|i| c.read(at, a + reg::HEADER + i as u16 * 4));
    if uncor != u32::MAX && uncor & !mask != 0 && want != Class::Corrected {
        out.push((aer::class_of(uncor & !mask, fatal), uncor & !mask, head));
        c.write(at, a + reg::UNCOR, uncor);
    }
    if cor != u32::MAX && cor != 0 {
        out.push((Class::Corrected, cor, [0; 4]));
        c.write(at, a + reg::COR, cor);
    }
    if let Some(p) = Cap::of(c, at) {
        p.acknowledge(c, cap::reg::DEVCTL, DEVSTA_ERRORS);
    }
    out
}

/// One look at every root port. Under `devices::CONTROL`.
pub(super) fn look(now: u64) {
    let ports: Vec<(Cap, u16)> = PORTS.lock().iter().filter(|p| p.aer != 0).map(|p| (p.cap, p.aer)).collect();
    for (p, a) in ports {
        let c = &mut Raum;
        let status = c.read(p.at, a + reg::ROOT_STATUS);
        let source = c.read(p.at, a + reg::ROOT_SOURCE);
        let r = aer::reported(status, source).at(&p, c.read(p.at, 0x18));
        if r == aer::Reported::default() {
            continue;
        }
        c.write(p.at, a + reg::ROOT_STATUS, status);
        // whom it named, and with more than one report (or a name nobody behind it has) everybody behind it
        let mut ats: Vec<(Bdf, Class)> = r.corrected.map(|x| (x, Class::Corrected)).into_iter().collect();
        ats.extend(r.uncorrected.map(|(x, fatal)| (x, if fatal { Class::Fatal } else { Class::Uncorrected })));
        if r.more {
            ats.extend(steck::functions(&p).into_iter().chain([p.at]).map(|x| (x, Class::Uncorrected)));
        }
        for (at, class) in ats {
            reported(&p, at, class, now);
        }
    }
}

/// The function `at` below the root port `root` reported an error of `class`.
fn reported(root: &Cap, at: Bdf, class: Class, now: u64) {
    let mut found = take(at, class);
    if found.is_empty() && class == Class::Fatal {
        // it cannot be asked any more: the link is the error
        found.push((class, 0, [0; 4]));
    }
    for (class, bits, head) in found {
        let (act, log) = {
            let mut seen = SEEN.lock();
            let i = seen.iter().position(|s| s.0 == at).unwrap_or_else(|| {
                seen.push((at, Counts::default()));
                seen.len() - 1
            });
            seen[i].1.error(class, now)
        };
        if log {
            let what = aer::names(class, bits).fold(String::new(), |s, n| if s.is_empty() { String::from(n) } else { s + ", " + n });
            let head = if class == Class::Corrected || head == [0; 4] { String::new() } else { alloc::format!(", paket {:08x} {:08x} {:08x} {:08x}", head[0], head[1], head[2], head[3]) };
            crate::kprintln!("[pcie] {:02x}:{:02x}.{}: fehler {}: {}{head}", at.bus, at.dev, at.func, class.text(), if what.is_empty() { "ohne angabe" } else { what.as_str() });
        }
        help(root, at, act, now);
    }
}

fn help(root: &Cap, at: Bdf, act: Act, now: u64) {
    match act {
        Act::Note => {}
        Act::Restart => crate::kprintln!("[pcie] {:02x}:{:02x}.{}: {}", at.bus, at.dev, at.func, crate::devices::hotplug::restart(at)),
        Act::ResetLink | Act::LetGo => {
            // the port the failing link starts at: the one above the function, or the function itself
            let Some(port) = above(at).or(Some(*root).filter(|p| p.kind == Kind::RootPort)) else { return };
            if act == Act::LetGo {
                crate::kprintln!("[pcie] {:02x}:{:02x}.{}: zu viele fehler, abgemeldet", at.bus, at.dev, at.func);
                let_go(&port, now);
            } else {
                reset_link(&port, now);
            }
        }
    }
}

/// The port whose link leads to `at`; the function itself if it is one.
fn above(at: Bdf) -> Option<Cap> {
    let c = &mut Raum;
    if let Some(p) = Cap::of(c, at).filter(|p| p.leads_down()) {
        return Some(p);
    }
    let bridges: Vec<Bdf> = DEVICES.lock().iter().filter(|b| !b.gone && b.dev.class == 0x06).map(|b| Bdf::new(b.dev.bus, b.dev.dev, b.dev.func)).collect();
    bridges.into_iter().filter(|&b| (c.read(b, 0x18) >> 8) as u8 == at.bus && at.bus != 0).find_map(|b| Cap::of(&mut Raum, b)).filter(|p| p.leads_down())
}

/// Resets the link of `port` (secondary bus reset, bridge control bit 6; PCIe 6.x §6.6.1: at least 2 ms, then 100 ms
/// before the first request), gives the functions behind it their configuration back and starts their drivers again.
/// What does not come back is let go of.
fn reset_link(port: &Cap, now: u64) {
    let c = &mut Raum;
    let ats = steck::functions(port);
    crate::kprintln!("[pcie] {:02x}:{:02x}.{}: verbindung wird zurueckgesetzt ({} funktion(en) dahinter)", port.at.bus, port.at.dev, port.at.func, ats.len());
    c.change(port.at, 0x3c, 1 << 22, 1 << 22);
    c.wait_ms(5);
    c.change(port.at, 0x3c, 1 << 22, 0);
    c.wait_ms(100);
    let missing = zustand::put_back(&ats);
    super::separate(ats.iter().copied());
    settle_slot(port);
    if !missing.is_empty() {
        crate::kprintln!("[pcie] {} funktion(en) antworten danach nicht: abgemeldet", missing.len());
        return let_go(port, now);
    }
    // what stood in the registers during the reset is no new error
    for &a in ats.iter().chain([&port.at]) {
        report_on(a);
    }
    for &a in &ats {
        if ultar_pcie::cap::Cap::of(c, a).is_none_or(|p| !matches!(p.kind, Kind::Upstream | Kind::Downstream)) {
            crate::kprintln!("[pcie] {:02x}:{:02x}.{}: {}", a.bus, a.dev, a.func, crate::devices::hotplug::restart(a));
        }
    }
}

/// The slot of `port` reported that its link went away and came back: that was the reset.
fn settle_slot(port: &Cap) {
    port.acknowledge(&mut Raum, cap::reg::SLTCTL, ultar_pcie::slot::ctl::LATCHED);
}

/// Everything behind `port` is let go of like something that was pulled.
fn let_go(port: &Cap, now: u64) {
    let ats = steck::functions(port);
    let watched = {
        let mut ports = PORTS.lock();
        let slot = ports.iter_mut().find(|p| p.cap.at == port.at).and_then(|p| p.slot.as_mut());
        slot.map(|s| s.settled(false)).is_some()
    };
    if watched {
        return steck::let_go(port, ats, steck::Then::Gone, now);
    }
    // a port without a slot: nothing comes there again before the next start
    crate::devices::hotplug::leave(&ats, false);
    crate::devices::hotplug::forget(&ats);
    zustand::forget(&ats);
}

/// Lines for `/proc/ultar/pcie`.
pub(super) fn text(s: &mut String) {
    if FIRMWARE.load(Ordering::Relaxed) {
        let _ = writeln!(s, "fehler: bei der firmware");
    }
    for (at, n) in SEEN.lock().iter() {
        let _ = writeln!(s, "fehler {:02x}:{:02x}.{}: berichtigt {} nicht berichtigt {} schwer {}", at.bus, at.dev, at.func, n.seen[0], n.seen[1], n.seen[2]);
    }
}
