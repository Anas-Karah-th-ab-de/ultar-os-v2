//! Interrupts of the xHCI host controllers: instead of looking at the event ring every 250 µs
//! while somebody uses keyboard or mouse, the controller says when the ring has entries (MSI-X or
//! MSI, interrupter 0, moderated to one interrupt per 250 µs). The handler acknowledges and
//! takes the input reports at once.
//!
//! The polling stays as the safety net: the timer still looks at the ring at every tick, and if
//! it keeps finding reports that no interrupt announced, the interrupts are not trusted any more
//! and the fast polling is back (see [`delivers`]).

use super::{r32, w32};
use crate::pci::PciDev;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

/// USBCMD bit: interrupter enable. USBSTS bit: event interrupt (write 1 to clear).
const CMD_INTE: u32 = 1 << 2;
const STS_EINT: u32 = 1 << 3;
/// Interrupter 0: management (bit 0 pending, write 1 to clear; bit 1 enable) and moderation.
const IMAN: u64 = 0x20;
const IMOD: u64 = 0x24;
/// Moderation interval in units of 250 ns: 250 µs.
const IMOD_250US: u32 = 1000;
/// Reports found by the timer without an interrupt before the interrupts count as broken.
const MISSED_MAX: u32 = 3;
/// An interrupt-delivered report counts as "now" for this long.
const FRESH_MS: u64 = 500;

/// Vector, operational registers, run-time registers of each controller with an interrupt.
static REGS: Mutex<alloc::vec::Vec<(u8, u64, u64)>> = Mutex::new(alloc::vec::Vec::new());
static COUNT: AtomicU64 = AtomicU64::new(0);
static COUNT_AT_TIMER: AtomicU64 = AtomicU64::new(0);
static MISSED: AtomicU32 = AtomicU32::new(0);
/// When an interrupt last delivered an input report (uptime ms; 0: never).
static LAST_DELIVERY: AtomicU64 = AtomicU64::new(0);

/// Interrupts taken, and reports the timer found without one.
pub fn counts() -> (u64, u32) {
    (
        COUNT.load(Ordering::Relaxed),
        MISSED.load(Ordering::Relaxed),
    )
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
    REGS.lock().push((vector, op, rt));
    w32(rt + IMOD, IMOD_250US);
    w32(rt + IMAN, r32(rt + IMAN) | 0b11);
    w32(op, r32(op) | CMD_INTE);
    Ok(vector)
}

fn on_interrupt(vector: u8) {
    let Some(regs) = REGS.try_lock() else { return };
    let Some(&(_, op, rt)) = regs.iter().find(|r| r.0 == vector) else {
        return;
    };
    drop(regs);
    w32(op + 4, STS_EINT);
    w32(rt + IMAN, r32(rt + IMAN) | 1);
    COUNT.fetch_add(1, Ordering::Relaxed);
    let before = crate::input::last_report();
    super::pump_input();
    if crate::input::last_report() != before {
        LAST_DELIVERY.store(crate::arch::uptime_ms().max(1), Ordering::Relaxed);
    }
}

/// The timer's look at the input devices (every tick of core 0). Finds it reports although no
/// interrupt came since its last look, the interrupt missed them.
pub fn timer_pump() {
    let before = crate::input::last_report();
    super::pump_input();
    let count = COUNT.load(Ordering::Relaxed);
    let quiet = COUNT_AT_TIMER.swap(count, Ordering::Relaxed) == count;
    if count > 0 && quiet && crate::input::last_report() != before {
        MISSED.fetch_add(1, Ordering::Relaxed);
    }
}

/// Whether input reports arrive by interrupt right now: then nobody has to poll fast.
pub fn delivers() -> bool {
    let t = LAST_DELIVERY.load(Ordering::Relaxed);
    t != 0
        && MISSED.load(Ordering::Relaxed) < MISSED_MAX
        && crate::arch::uptime_ms().saturating_sub(t) < FRESH_MS
}
