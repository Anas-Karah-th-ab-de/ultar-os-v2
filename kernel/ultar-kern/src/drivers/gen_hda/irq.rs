//! The HDA controller's interrupt: a running stream reports each finished part of its ring.
//! The handler acknowledges the stream and wakes the programs that wait to write or read sound
//! (they looked at the position only when the scheduler's paced pass let them).

use super::{r32, w32, w8};
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

const INTCTL: u64 = 0x20;
const INTSTS: u64 = 0x24;
/// INTCTL: global enable; bits 0..29 enable the streams.
const GIE: u32 = 1 << 31;
/// Stream control bit: interrupt on completion of a buffer part. Status bit: such a part ended.
pub(super) const IOCE: u8 = 1 << 2;
const BCIS: u8 = 1 << 2;

/// Register base of the controller with an interrupt (0: none).
static BASE: AtomicU64 = AtomicU64::new(0);
static COUNT: AtomicU64 = AtomicU64::new(0);
/// Vector of the controller's interrupt (0: none).
static VECTOR: AtomicU8 = AtomicU8::new(0);

/// Interrupts taken.
pub fn count() -> u64 {
    COUNT.load(Ordering::Relaxed)
}

/// The line of `/proc/ultar/geraet` (4.7d): `ton-irq=<vector> <count>`, or `ton-irq=keine`
/// without an interrupt; nothing without an HDA controller. Read by
/// `ultar-hal-system` `KernelDeviceInfo::sound_interrupts`.
pub fn line() -> String {
    match (BASE.load(Ordering::Relaxed), VECTOR.load(Ordering::Relaxed)) {
        (0, _) if super::HDA.lock().is_none() => String::new(),
        (0, _) | (_, 0) => String::from("ton-irq=keine\n"),
        (_, v) => format!("ton-irq={v:#x} {}\n", count()),
    }
}

/// Gives the controller at `m` an interrupt; streams switch theirs on when they start.
pub(super) fn setup(d: &PciDev, m: u64) -> Result<u8, &'static str> {
    if !crate::msi::has_msi(d) {
        return Err("no MSI capability");
    }
    let vector = crate::msi::alloc(on_interrupt).ok_or("no free interrupt vector")?;
    if let Err(e) = crate::msi::program_msi(d, vector, crate::apic::id()) {
        crate::msi::free(vector);
        return Err(e);
    }
    BASE.store(m, Ordering::Relaxed);
    VECTOR.store(vector, Ordering::Relaxed);
    Ok(vector)
}

/// Takes the interrupt of the controller at `m` away (its driver is unbound).
pub(super) fn release(m: u64) {
    w32(m + INTCTL, 0);
    if BASE.compare_exchange(m, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        let vector = VECTOR.swap(0, Ordering::Relaxed);
        if vector != 0 {
            crate::msi::free(vector);
        }
    }
}

/// Whether the stream with descriptor `sd` may ask for interrupts; switches its line on.
pub(super) fn enable(sd: u64) -> bool {
    let m = BASE.load(Ordering::Relaxed);
    if m == 0 || sd < m + 0x80 {
        return false;
    }
    let n = (sd - m - 0x80) / 0x20;
    if n >= 30 {
        return false;
    }
    w32(m + INTCTL, r32(m + INTCTL) | GIE | 1 << n);
    true
}

fn on_interrupt(_vector: u8) {
    let m = BASE.load(Ordering::Relaxed);
    if m == 0 {
        return;
    }
    let streams = r32(m + INTSTS) & 0x3fff_ffff;
    if streams == 0 || streams == 0x3fff_ffff {
        return;
    }
    for n in (0..30u64).filter(|n| streams & 1 << n != 0) {
        w8(m + 0x80 + n * 0x20 + 3, BCIS);
    }
    COUNT.fetch_add(1, Ordering::Relaxed);
    crate::proc::device_wake();
}
