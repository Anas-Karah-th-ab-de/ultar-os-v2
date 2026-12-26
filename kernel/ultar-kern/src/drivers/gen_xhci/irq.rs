//! Interrupts of the xHCI host controllers (4.7b, second design): the controller says when its
//! event ring has entries (MSI-X or MSI, interrupter 0, moderated to one interrupt per 250 µs).
//! The handler only acknowledges (USBSTS.EINT, IMAN.IP), notes "announced" and wakes the waiting
//! programs; the reports are taken only by core 0's tick (`timer_pump`), the same path as without
//! an interrupt. The first design took the reports in the handler (`pump_input` in interrupt
//! context) and froze the Beelink as soon as the pointer moved (04.12.2026).
//!
//! Why it froze (found in the code, 24.12.2026; `docs/OFFEN-PLAN.md` 4.7b): system calls run with
//! interrupts off, but core 0 also runs kernel code with interrupts on – the drivers' probes at the
//! start, and between two programs the main loop (`proc::run_all`: `run_one` ends with `sti`, then
//! `syscall::poll_input`, `socket::poll` … until `idle` closes them again). That code allocates all
//! the time (received frames), and the heap's lock (`heap.rs` `SMALL`) does not close interrupts.
//! `pump_input` allocates, too, once a program reads the pointer: every report is queued. An
//! interrupt that met core 0 inside the heap spun for a lock its own core held, with interrupts off:
//! for good. The timer does not do this – it looks at the input only when it interrupted a program.
//! So a handler here must not allocate and take no lock that anybody holds with interrupts on: only
//! `REGS`, and that by trying.
//!
//! Whether the interrupt keeps its word is counted by `ultar_zeiger::unterbrechung::Waechter`:
//! reports found at a tick with an announced interrupt are a delivery, reports found shortly before
//! theirs are counted apart ([`on_its_way`]: it is held back by the moderation, or waits for the tick
//! to end), reports found without one (after interrupts came at all) were missed. Fast polling while
//! somebody types or points stays (the reading happens at the tick); it is not switched off by
//! deliveries any more.
//!
//! The kernel feature `xhci-irq` switches it, on by default since the device ran three hours with it
//! (26.12.2026: 770 000 interrupts, 909 reports delivered, 43 read shortly before theirs, none missed).

use super::{r32, w32};
use crate::pci::PciDev;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_zeiger::unterbrechung::{Meldung, Waechter};

/// USBCMD bit: interrupter enable. USBSTS bit: event interrupt (write 1 to clear).
const CMD_INTE: u32 = 1 << 2;
const STS_EINT: u32 = 1 << 3;
/// Interrupter 0: management (bit 0 pending, write 1 to clear; bit 1 enable) and moderation.
const IMAN: u64 = 0x20;
const IMOD: u64 = 0x24;
/// Moderation interval in units of 250 ns: 250 µs.
const IMOD_250US: u32 = 1000;

/// Vector, operational registers, run-time registers of each controller with an interrupt, and the APIC it goes to.
static REGS: Mutex<alloc::vec::Vec<(u8, u64, u64, u32)>> = Mutex::new(alloc::vec::Vec::new());
static COUNT: AtomicU64 = AtomicU64::new(0);
/// An interrupt came since the last tick took the reports (set by the handler, taken by the tick).
static ANNOUNCED: AtomicBool = AtomicBool::new(false);
/// Some controller got its interrupt.
static SET_UP: AtomicBool = AtomicBool::new(false);
/// What the interrupts did so far (only the tick touches it).
static WATCH: Mutex<Waechter> = Mutex::new(Waechter::new());

/// The line of `/proc/ultar/geraet`: `xhci-irq=aus` (switched off), `xhci-irq=keine` (on, but no
/// controller got one) or `xhci-irq=<interrupts> <delivered> <missed> <found shortly before theirs>`.
pub fn line(on: bool) -> alloc::string::String {
    if !on {
        return alloc::string::String::from("xhci-irq=aus\n");
    }
    // no lock here: the handler only tries its lock and would leave an interrupt unacknowledged
    if !SET_UP.load(Ordering::Relaxed) {
        return alloc::string::String::from("xhci-irq=keine\n");
    }
    let n = COUNT.load(Ordering::Relaxed);
    let (delivered, early, missed) = WATCH.try_lock().map(|w| w.zahlen()).unwrap_or((0, 0, 0));
    alloc::format!("xhci-irq={n} {delivered} {missed} {early}\n")
}

/// Gives the started controller an interrupt (its ring is polled as before when this fails).
pub(super) fn setup(d: &PciDev, op: u64, rt: u64) -> Result<u8, &'static str> {
    let vector = crate::msi::alloc(on_interrupt).ok_or("no free interrupt vector")?;
    let apic = crate::apic::id();
    let done = if crate::msi::has_msix(d) {
        crate::msi::program_msix(d, &[crate::msi::MsixEntry { index: 0, vector }], apic)
    } else {
        crate::msi::program_msi(d, vector, apic)
    };
    if let Err(e) = done {
        crate::msi::free(vector);
        return Err(e);
    }
    // (interrupts off: the handler of a controller set up before only tries this lock)
    crate::apic::without_interrupts(|| REGS.lock().push((vector, op, rt, apic)));
    SET_UP.store(true, Ordering::Relaxed);
    w32(rt + IMOD, IMOD_250US);
    w32(rt + IMAN, r32(rt + IMAN) | 0b11);
    w32(op, r32(op) | CMD_INTE);
    Ok(vector)
}

/// Takes the interrupt off the controller `d` again (its registers at `op`), if it has one.
pub(super) fn release(d: &PciDev, op: u64) {
    let had = crate::apic::without_interrupts(|| {
        let mut regs = REGS.lock();
        regs.iter().position(|r| r.1 == op).map(|i| regs.swap_remove(i).0)
    });
    let Some(vector) = had else { return };
    w32(op, r32(op) & !CMD_INTE);
    crate::msi::off(d);
    crate::msi::free(vector);
}

fn on_interrupt(vector: u8) {
    let Some(regs) = REGS.try_lock() else { return };
    let Some(&(_, op, rt, _)) = regs.iter().find(|r| r.0 == vector) else { return };
    drop(regs);
    // acknowledge and wake - nothing else here: no controller lock, no ring, no reports
    w32(op + 4, STS_EINT);
    w32(rt + IMAN, r32(rt + IMAN) | 1);
    COUNT.fetch_add(1, Ordering::Relaxed);
    ANNOUNCED.store(true, Ordering::Release);
    crate::proc::device_wake();
}

/// Whether the interrupt of an event found just now cannot have come yet: its controller holds it back (the
/// moderation counter runs, at most 250 µs after the one before), it waits in this core's APIC for the tick to end, or
/// it goes to another core, which is held up – that is why this one looks (`proc::between`).
fn on_its_way() -> bool {
    crate::apic::without_interrupts(|| {
        let Some(regs) = REGS.try_lock() else { return false };
        let me = crate::apic::id();
        regs.iter().any(|&(vector, _, rt, to)| to != me || r32(rt + IMOD) >> 16 != 0 || crate::apic::requested(vector))
    })
}

/// The tick's look at the input devices (every tick of core 0).
pub fn timer_pump() {
    let announced = ANNOUNCED.swap(false, Ordering::Acquire);
    let before = crate::input::last_report();
    if !super::pump_input() {
        // the controller is in use elsewhere (sound, a disk): what was announced stays announced
        ANNOUNCED.fetch_or(announced, Ordering::AcqRel);
        return;
    }
    let new = crate::input::last_report() != before;
    let word = match announced {
        true => Meldung::Kam,
        // (asked only for a report nobody announced: a register of the controller is slow to read)
        false if new && on_its_way() => Meldung::Unterwegs,
        false => Meldung::Keine,
    };
    if let Some(mut w) = WATCH.try_lock() {
        w.takt(word, COUNT.load(Ordering::Relaxed), new, crate::arch::uptime_ms());
    }
}

