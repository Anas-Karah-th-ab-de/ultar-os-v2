//! Line interrupts (INTx) of a handle, for devices without MSI (Intel 8254x, Realtek RTL8139).
//!
//! The kernel drives no IOAPIC line (`iommu/ir.rs`): a line interrupt is never delivered as one.
//! Instead the device's line stays switched off at the device (command bit 10, "INTx disable", PCI
//! 2.3) for as long as the handle uses it, and the kernel looks at the device's own "interrupt
//! pending" bit (status bit 3, which the device keeps current with the line switched off) on the
//! same path that polls the kernel's own network cards (`socket::poll`). Like VFIO's INTx masking,
//! one report per wait: after a report the slot looks no further until the holder reads again –
//! by then it has taken the cause from its device; if the device still holds the bit, the next look
//! reports it again (level semantics).
//!
//! What this gives a device: nothing beyond a bit in its own configuration space. It raises no
//! vector and no line, so a shared line or an interrupt storm cannot reach the kernel or another
//! device; its messages stay blocked by the remapping table like those of every handle.

use core::sync::atomic::{AtomicU32, AtomicU8, AtomicUsize, Ordering};

/// Per slot: `OFF`, `ARMED` (the holder waits: look) or `REPORTED` (reported, the holder has not
/// read since).
static STATE: [AtomicU8; super::SLOTS] = [const { AtomicU8::new(OFF) }; super::SLOTS];
/// Per slot: `bus << 8 | dev << 3 | func` of the device.
static BDF: [AtomicU32; super::SLOTS] = [const { AtomicU32::new(0) }; super::SLOTS];
/// Slots that use their line (the poll path does nothing without one).
static IN_USE: AtomicUsize = AtomicUsize::new(0);
/// Reports since boot (`/proc/ultar/pci-griffe`).
static REPORTS: AtomicU32 = AtomicU32::new(0);

const OFF: u8 = 0;
const ARMED: u8 = 1;
const REPORTED: u8 = 2;

/// Command bit 10: the device's line off.
pub(super) const INTX_OFF: u32 = 1 << 10;
/// Status bit 3: the device has an interrupt pending.
const PENDING: u32 = 1 << 19;

/// Whether `d` can report through its pending bit: it has a line (interrupt pin) and keeps command
/// bit 10 (devices before PCI 2.3 ignore it, and their status bit 3 means nothing). Leaves the line
/// switched off.
pub(super) fn usable(d: &crate::pci::PciDev) -> bool {
    if d.r8(0x3d) == 0 {
        return false;
    }
    let cmd = d.r32(0x04) & 0xffff;
    // the upper half is the status register (write 1 to clear): zeroes there
    d.w32(0x04, cmd | INTX_OFF);
    d.r32(0x04) & INTX_OFF != 0
}

/// Slot `slot` uses the line of `d` from now on (armed: the first `read` may already find it).
pub(super) fn on(slot: usize, d: &crate::pci::PciDev) {
    BDF[slot].store((d.bus as u32) << 8 | (d.dev as u32) << 3 | d.func as u32, Ordering::Release);
    if STATE[slot].swap(ARMED, Ordering::AcqRel) == OFF {
        IN_USE.fetch_add(1, Ordering::AcqRel);
    }
}

/// Slot `slot` gives its line up (the handle goes).
pub(super) fn off(slot: usize) {
    if STATE[slot].swap(OFF, Ordering::AcqRel) != OFF {
        IN_USE.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether slot `slot` uses its line.
pub(super) fn used(slot: usize) -> bool {
    STATE[slot].load(Ordering::Acquire) != OFF
}

/// The holder of `slot` is about to look for reports: look at its device again.
pub(super) fn rearm(slot: usize) {
    let _ = STATE[slot].compare_exchange(REPORTED, ARMED, Ordering::AcqRel, Ordering::Acquire);
}

/// One look at every armed line (`socket::poll`): a device with its pending bit set is reported to
/// its holder as entry 0 of the `read` mask.
pub fn poll() {
    if IN_USE.load(Ordering::Acquire) == 0 {
        return;
    }
    for slot in 0..super::SLOTS {
        if STATE[slot].load(Ordering::Acquire) != ARMED {
            continue;
        }
        let bdf = BDF[slot].load(Ordering::Acquire);
        let (bus, dev, func) = ((bdf >> 8) as u8, (bdf >> 3 & 0x1f) as u8, (bdf & 7) as u8);
        let word = crate::pci::read32x(bus, dev, func, 0x04).unwrap_or_else(|| crate::pci::read32(bus, dev, func, 0x04));
        // a device that is gone reads all ones: no report (the driver finds out from its registers)
        if word == u32::MAX || word & PENDING == 0 {
            continue;
        }
        if STATE[slot].compare_exchange(ARMED, REPORTED, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            REPORTS.fetch_add(1, Ordering::Relaxed);
            super::report(slot, 0);
        }
    }
}

/// Reports since boot.
pub(super) fn reports() -> u32 {
    REPORTS.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_report_per_wait() {
        let slot = super::super::SLOTS - 1;
        STATE[slot].store(ARMED, Ordering::Release);
        assert!(STATE[slot].compare_exchange(ARMED, REPORTED, Ordering::AcqRel, Ordering::Acquire).is_ok());
        // a second look before the holder read: nothing
        assert!(STATE[slot].compare_exchange(ARMED, REPORTED, Ordering::AcqRel, Ordering::Acquire).is_err());
        rearm(slot);
        assert_eq!(STATE[slot].load(Ordering::Acquire), ARMED);
        STATE[slot].store(OFF, Ordering::Release);
        rearm(slot);
        assert_eq!(STATE[slot].load(Ordering::Acquire), OFF, "rearm never switches a line on");
    }
}
