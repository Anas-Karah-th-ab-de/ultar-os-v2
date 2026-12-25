//! A DMA fault storm of a device held by a driver process (OFFEN-PLAN 7.27): the IOMMU's fault handling has
//! already switched its bus mastering off ([`crate::iommu`] `fault.rs`, fail-closed). Then the process that
//! holds the device is ended: its handle's teardown (`abbau.rs`) resets the device and frees its DMA buffers,
//! and `ultar-init` starts the driver again (with its back-off and crash-loop limit). Only a storm stop of a
//! device that was reset completely leaves the stop list (`iommu::lift_after_reset`, HW-11) – without a reset
//! it stays stopped until the next start, and the process gets `EIO` (`pci.rs`) and cannot switch bus
//! mastering on again (`cfg.rs`).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::SLOTS;
use ultar_iommu::persist::Faults;

/// Per slot: the process group that bound it (0: free).
static HOLDER: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Per slot: bus << 16 | device << 8 | function, + 1 (0: free).
static ADDR: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

/// The devices a process bound so far ([`key`]) and when it did so first (ms since the start of the kernel).
static FIRST: spin::Mutex<[(u32, u64); SLOTS]> = spin::Mutex::new([(0, 0); SLOTS]);

/// Per slot: the DMA faults of its device since it was bound.
static FAULTS: spin::Mutex<[Faults; SLOTS]> = spin::Mutex::new([const { Faults::NONE }; SLOTS]);
/// Driver processes ended because their device kept faulting (`/proc/ultar/pci-griffe`).
static ENDED: AtomicU64 = AtomicU64::new(0);

fn key((bus, dev, func): (u8, u8, u8)) -> u32 {
    ((bus as u32) << 16 | (dev as u32) << 8 | func as u32) + 1
}

/// The process that holds the device at `bdf`.
pub fn process(bdf: (u8, u8, u8)) -> Option<u64> {
    slot_of(bdf).map(|(_, tgid)| tgid)
}

/// `bind`: slot `slot` now belongs to process group `tgid`.
pub(super) fn bound(slot: usize, tgid: u64, bdf: (u8, u8, u8)) {
    FAULTS.lock()[slot] = Faults::NONE;
    HOLDER[slot].store(tgid, Ordering::Release);
    ADDR[slot].store(key(bdf), Ordering::Release);
    let mut first = FIRST.lock();
    if !first.iter().any(|f| f.0 == key(bdf)) {
        if let Some(free) = first.iter_mut().find(|f| f.0 == 0) {
            *free = (key(bdf), crate::arch::uptime_ms());
        }
    }
}

/// When a process first bound the device (ms since the start of the kernel).
pub fn first_bound(bdf: (u8, u8, u8)) -> Option<u64> {
    FIRST.lock().iter().find(|f| f.0 == key(bdf)).map(|f| f.1)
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

/// Processes ended so far because of lasting faults below the storm.
pub(super) fn ended() -> u64 {
    ENDED.load(Ordering::Relaxed)
}

/// The IOMMU blocked a DMA of `bus:dev.func`, fewer than a storm: when a driver process holds the device and the faults
/// go on (`ultar_iommu::persist`), the process ends as after a storm - the driver cannot see it itself (an RTL8139
/// reports every frame as sent), and only the reset of the handle's teardown brings the device back to what it
/// was given. Called like [`dma_sturm`].
pub fn dma_fehler(bus: u8, dev: u8, func: u8) {
    let Some((slot, tgid)) = slot_of((bus, dev, func)) else { return };
    if !FAULTS.lock()[slot].fault(crate::arch::uptime_ms()) {
        return;
    }
    FAULTS.lock()[slot] = Faults::NONE;
    ENDED.fetch_add(1, Ordering::Relaxed);
    crate::kprintln!("[pci-griff] {bus:02x}:{dev:02x}.{func}: anhaltende dma-fehler - treiberprozess {tgid} wird beendet");
    crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
}

/// The device `bus:dev.func` worked with the domain of another one (`iommu/kontext.rs`, the entry is right again):
/// what it read and wrote meanwhile nobody knows, so the driver process holding it ends and the teardown resets it.
/// Called like [`dma_sturm`].
pub fn falsche_domaene(bus: u8, dev: u8, func: u8) {
    let Some((_, tgid)) = slot_of((bus, dev, func)) else { return };
    let cmd = crate::pci::read32(bus, dev, func, 4) & 0xffff;
    crate::pci::write32(bus, dev, func, 4, cmd & !(1 << 2));
    crate::kprintln!("[pci-griff] {bus:02x}:{dev:02x}.{func}: falsche domaene - treiberprozess {tgid} wird beendet");
    crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
}

/// The kernel needs the device back (it leaves its slot, or what leads to it failed): the driver process that holds it
/// ends, its handle's teardown lets go of the device ([`holds`]). `false`: nobody holds it. Called like [`dma_sturm`].
pub fn take_back(bdf: (u8, u8, u8)) -> bool {
    let Some((_, tgid)) = slot_of(bdf) else { return false };
    crate::kprintln!("[pci-griff] {:02x}:{:02x}.{}: geraet geht an den kern zurueck - treiberprozess {tgid} wird beendet", bdf.0, bdf.1, bdf.2);
    crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
    true
}

/// Whether a handle still holds the device.
pub fn holds(bdf: (u8, u8, u8)) -> bool {
    super::HELD.lock().contains(&bdf)
}

/// The IOMMU stopped the device `bus:dev.func` for a fault storm: the driver process holding it ends.
/// Called by the fault evaluation outside interrupts (`proc::waechter` on core 0 of the scheduler, console `iommu`), never under the process table's lock.
pub fn dma_sturm(bus: u8, dev: u8, func: u8) {
    let Some((_, tgid)) = slot_of((bus, dev, func)) else { return };
    crate::kprintln!("[pci-griff] {bus:02x}:{dev:02x}.{func}: dma-fehlersturm - treiberprozess {tgid} wird beendet");
    crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
}
