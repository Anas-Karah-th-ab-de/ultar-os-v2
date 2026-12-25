//! The NPU's interrupt in the kernel: one MSI to the core that bound the device. The handler
//! acknowledges and masks what fired (`ultar_intel_npu::irq`) and wakes the threads that wait for
//! a job; they read the queues and let the sources through again ([`rearm`]). Without the
//! interrupt (no MSI, or none arrived yet) waiting threads are woken by the fast timer.

use super::hw::Mmio;
use crate::pci::PciDev;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use spin::Mutex;
use ultar_intel_npu::irq;

/// Register access for the handler: its own handle on the NPU's blocks.
static REGS: Mutex<Option<Mmio>> = Mutex::new(None);
/// The firmware runs and the sources are enabled.
static ARMED: AtomicBool = AtomicBool::new(false);
/// Sources are masked until the queues were read.
static MASKED: AtomicBool = AtomicBool::new(false);
/// Interrupts taken with a source of ours.
static COUNT: AtomicU64 = AtomicU64::new(0);
/// Times the handler ran at all, and times the sources were let through again.
static CALLS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The vector of the device's messages (0: none).
static VECTOR: AtomicU8 = AtomicU8::new(0);

/// Handler runs, interrupts with a source of ours, re-arms - for reports.
pub fn counts() -> [u64; 3] {
    [CALLS[0].load(Ordering::Relaxed), COUNT.load(Ordering::Relaxed), CALLS[1].load(Ordering::Relaxed)]
}

/// Whether interrupts arrive (set up and at least one taken).
pub fn working() -> bool {
    REGS.try_lock().is_some_and(|r| r.is_some()) && COUNT.load(Ordering::Relaxed) > 0
}

/// Interrupts taken so far.
pub fn count() -> u64 {
    COUNT.load(Ordering::Relaxed)
}

/// Points the device's MSI at this core (at bind time; the sources stay masked until [`arm`]).
pub fn setup(d: &PciDev, mmio: &Mmio) -> Result<u8, &'static str> {
    if !crate::msi::has_msi(d) {
        return Err("no MSI capability");
    }
    let vector = crate::msi::alloc(on_interrupt).ok_or("no free interrupt vector")?;
    if let Err(e) = crate::msi::program_msi(d, vector, crate::apic::id()) {
        crate::msi::free(vector);
        return Err(e);
    }
    *REGS.lock() = Some(mmio.alias());
    VECTOR.store(vector, Ordering::Relaxed);
    Ok(vector)
}

/// The driver leaves the device (its sources are off, [`disarm`]): no message, no handler any more.
pub fn release(d: &PciDev) {
    crate::msi::off(d);
    crate::apic::without_interrupts(|| *REGS.lock() = None);
    MASKED.store(false, Ordering::Relaxed);
    match VECTOR.swap(0, Ordering::Relaxed) {
        0 => {}
        v => crate::msi::free(v),
    }
}

/// The firmware runs: let its interrupt through.
pub fn arm(mmio: &mut Mmio) {
    if REGS.lock().is_none() {
        return;
    }
    MASKED.store(false, Ordering::Relaxed);
    irq::enable(mmio);
    ARMED.store(true, Ordering::Release);
}

/// Before the firmware stops and the NPU is powered down.
pub fn disarm(mmio: &mut Mmio) {
    if ARMED.swap(false, Ordering::AcqRel) {
        irq::disable(mmio);
    }
}

/// The queues were read: sources the handler masked may interrupt again.
pub fn rearm(mmio: &mut Mmio) {
    if ARMED.load(Ordering::Acquire) && MASKED.swap(false, Ordering::AcqRel) {
        CALLS[1].fetch_add(1, Ordering::Relaxed);
        irq::rearm(mmio);
    }
}

/// The interrupt handler (interrupts are off).
fn on_interrupt(_vector: u8) {
    CALLS[0].fetch_add(1, Ordering::Relaxed);
    if !ARMED.load(Ordering::Acquire) {
        return; // the IP block may be without power: its registers are not touched
    }
    let Some(mut guard) = REGS.try_lock() else { return };
    let Some(mmio) = guard.as_mut() else { return };
    let fired = irq::handle(mmio);
    super::run::note_clock(mmio);
    drop(guard);
    if fired != 0 {
        MASKED.store(true, Ordering::Release);
        COUNT.fetch_add(1, Ordering::Relaxed);
        crate::proc::device_wake();
    }
}
