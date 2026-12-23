//! A DMA fault storm of a device held by a driver process (OFFEN-PLAN 7.27): the IOMMU's fault handling has
//! already switched its bus mastering off ([`crate::iommu`] `fault.rs`, fail-closed). Then the process that
//! holds the device is ended: its handle's teardown (`abbau.rs`) resets the device and frees its DMA buffers,
//! and `ultar-init` starts the driver again (with its back-off and crash-loop limit). Only a storm stop of a
//! device that was reset completely leaves the stop list (`iommu::lift_after_reset`, HW-11) – without a reset
//! it stays stopped until the next start, and the process gets `EIO` (`pci.rs`) and cannot switch bus
//! mastering on again (`cfg.rs`).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::SLOTS;

/// Per slot: the process group that bound it (0: free).
static HOLDER: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Per slot: bus << 16 | device << 8 | function, + 1 (0: free).
static ADDR: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

fn key((bus, dev, func): (u8, u8, u8)) -> u32 {
    ((bus as u32) << 16 | (dev as u32) << 8 | func as u32) + 1
}

/// `bind`: slot `slot` now belongs to process group `tgid`.
pub(super) fn bound(slot: usize, tgid: u64, bdf: (u8, u8, u8)) {
    HOLDER[slot].store(tgid, Ordering::Release);
    ADDR[slot].store(key(bdf), Ordering::Release);
}

/// The process group that holds `slot` (0: free).
pub(super) fn holder(slot: usize) -> u64 {
    HOLDER[slot].load(Ordering::Acquire)
}

/// The slot of the device `bus:dev.func` and the process group that holds it.
pub(super) fn slot_of(bdf: (u8, u8, u8)) -> Option<(usize, u64)> {
    let slot = (0..SLOTS).find(|&s| ADDR[s].load(Ordering::Acquire) == key(bdf))?;
    Some((slot, holder(slot))).filter(|h| h.1 != 0)
}

/// The handle's teardown: the slot is free (the stop itself is the teardown's: `abbau.rs`).
pub(super) fn released(slot: usize) {
    HOLDER[slot].store(0, Ordering::Release);
    ADDR[slot].store(0, Ordering::Release);
}

/// The kernel stopped the DMA of `bus:dev.func` (`iommu::stop_device`, any reason): the driver process that
/// holds it learns it at its next wait (`EIO`). Only atomics.
pub fn dma_stopped(bus: u8, dev: u8, func: u8) {
    let k = key((bus, dev, func));
    for slot in (0..SLOTS).filter(|&s| ADDR[s].load(Ordering::Acquire) == k) {
        super::key(slot).changed(crate::kernspeed::Src::Geraet);
    }
}

/// The IOMMU stopped the device `bus:dev.func` for a fault storm: the driver process holding it ends.
/// Called by the fault evaluation outside interrupts (`proc::waechter` on core 0 of the scheduler, console `iommu`), never under the process table's lock.
pub fn dma_sturm(bus: u8, dev: u8, func: u8) {
    let Some((_, tgid)) = slot_of((bus, dev, func)) else { return };
    crate::kprintln!("[pci-griff] {bus:02x}:{dev:02x}.{func}: dma-fehlersturm - treiberprozess {tgid} wird beendet");
    crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
}
