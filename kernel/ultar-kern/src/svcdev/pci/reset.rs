//! What the release of a device handle does to the device itself (see `svcdev/pci/abbau.rs`): its
//! messages off, the wait until it has no transaction outstanding, a reset where the function has
//! one (function-level, else power management) and the check that it answers again (SA-3 N-05).

use crate::pci::PciDev;
use ultar_iommu::stop::Reset;

/// How long the teardown waits for outstanding transactions and for the device after its reset.
pub(super) const WAIT_MS: u64 = 1000;

/// MSI and MSI-X of `d` off (capability bits only; vectors are freed by the caller).
pub(super) fn messages_off(d: &PciDev) {
    for (at, id) in d.caps() {
        let head = d.r32(at);
        match id {
            0x05 => d.w32(at, head & !(1 << 16)),
            0x11 => d.w32(at, (head & !(1 << 31)) | 1 << 30),
            _ => {}
        }
    }
}

/// The PCI Express capability of `d`, if it has one.
fn pcie(d: &PciDev) -> Option<u8> {
    d.caps().into_iter().find(|&(_, id)| id == 0x10).map(|(at, _)| at)
}

fn pause(ms: u64) {
    let end = crate::arch::uptime_ms() + ms;
    while crate::arch::uptime_ms() < end {
        core::hint::spin_loop();
    }
}

/// Waits (at most [`WAIT_MS`]) until the PCIe Device Status of `d` reports no transaction pending
/// (bit 5, PCIe Base 6.x §7.5.3.5) – after bus mastering went off, a request the device already
/// issued may still be in flight. `true`: still pending after the wait. A device without the
/// capability has nothing to report (`false`).
pub(super) fn still_pending(d: &PciDev) -> bool {
    let Some(at) = pcie(d) else { return false };
    let end = crate::arch::uptime_ms() + WAIT_MS;
    loop {
        if d.r32(at + 8) >> 16 & 1 << 5 == 0 {
            return false;
        }
        if crate::arch::uptime_ms() >= end {
            return true;
        }
        pause(1);
    }
}

/// The header dwords 0x0c..=0x3c (cache line, BARs, subsystem, ROM, interrupt line) and the
/// command word – what a reset clears and the next binding needs back (like Linux'
/// `pci_save_state`/`pci_restore_state`; without it BAR 0 read `0xffffffff` after an FLR: device G1,
/// E610, 13.12.2026).
struct Saved {
    header: [u32; 13],
    cmd: u32,
}

fn save(d: &PciDev) -> Saved {
    Saved { header: core::array::from_fn(|i| d.r32(0x0c + i as u8 * 4)), cmd: d.r32(0x04) & 0xffff }
}

/// Writes the header back, the command register last with bus mastering off.
fn restore(d: &PciDev, s: &Saved) {
    for (i, v) in s.header.iter().enumerate() {
        d.w32(0x0c + i as u8 * 4, *v);
    }
    // (the status half is RW1C: writing 0 there leaves it)
    d.w32(0x04, s.cmd & !(1 << 2));
}

/// PCIe function-level reset (PCIe Base 6.x §6.6.2): Device Capabilities bit 28 says whether the
/// function has it; bit 15 of Device Control starts it, and the function is ready again after
/// 100 ms. Device Control and Device Control 2 are kept and written back with the header.
/// `false`: the function has no FLR (nothing was done).
fn function_level_reset(d: &PciDev) -> bool {
    let Some(at) = pcie(d) else { return false };
    if d.r32(at + 4) >> 28 & 1 == 0 {
        return false;
    }
    let saved = save(d);
    let (devctl, devctl2) = (d.r32(at + 8) & 0xffff, d.r32(at + 0x28) & 0xffff);
    d.w32(at + 8, devctl | 1 << 15);
    pause(100);
    restore(d, &saved);
    d.w32(at + 8, devctl & !(1 << 15));
    d.w32(at + 0x28, devctl2);
    d.w32(0x04, saved.cmd & !(1 << 2));
    true
}

/// Power-management reset (PCI Power Management 1.2 §5.4, Linux `pci_pm_reset`): D3hot and back to
/// D0 resets a function that says it does not keep its state (PMCSR bit 3 `No_Soft_Reset` = 0);
/// 10 ms after each transition. `false`: no PM capability, or the function keeps its state.
fn pm_reset(d: &PciDev) -> bool {
    let Some((at, _)) = d.caps().into_iter().find(|&(_, id)| id == 0x01) else { return false };
    let csr = d.r32(at + 4);
    if csr & 1 << 3 != 0 {
        return false;
    }
    let saved = save(d);
    // PME status (bit 15) is RW1C: written as 0; the power state is bits 1:0
    let keep = csr & !(3 | 1 << 15);
    d.w32(at + 4, keep | 3);
    pause(10);
    d.w32(at + 4, keep);
    pause(10);
    restore(d, &saved);
    true
}

/// Resets `d`: function-level reset where it has one (every teardown, as before HW-11); the
/// power-management reset only when `needed` (transactions still pending, or the kernel stopped
/// the device's DMA) – a normal teardown of a device without FLR stays as it was, D3hot is not
/// tried on hardware where it was never needed.
pub(super) fn reset(d: &PciDev, needed: bool) -> Reset {
    if function_level_reset(d) {
        Reset::Flr
    } else if needed && pm_reset(d) {
        Reset::Pm
    } else {
        Reset::None
    }
}

/// Whether `d` answers again after a reset (at most [`WAIT_MS`]): its vendor id is neither all
/// ones (no answer) nor 0x0001 (configuration request retry status).
pub(super) fn back(d: &PciDev) -> bool {
    let end = crate::arch::uptime_ms() + WAIT_MS;
    loop {
        let vendor = d.r32(0) & 0xffff;
        if vendor != 0xffff && vendor != 0x0001 {
            return true;
        }
        if crate::arch::uptime_ms() >= end {
            return false;
        }
        pause(1);
    }
}

/// The device did not confirm to its driver in the kernel that it stopped: bus mastering off, what is under way ends,
/// then the reset every function has the same (function-level, else power management). `true`: it was done and the
/// device answers again, so it touches no memory of before any more (`devices::take_off`).
pub fn by_force(d: &PciDev) -> bool {
    d.w32(0x04, d.r32(0x04) & 0xffff & !(1 << 2));
    messages_off(d);
    let pending = still_pending(d);
    let how = reset(d, true);
    let done = how != Reset::None && back(d);
    crate::kprintln!("[devices] {}: stop not confirmed, {}{}", d.id(), text(how), if pending { ", transactions pending" } else { "" });
    done
}

/// The word for the log.
pub(super) fn text(r: Reset) -> &'static str {
    match r {
        Reset::Flr => "flr",
        Reset::Pm => "pm-reset",
        Reset::None => "ohne reset (geraet kann es nicht)",
    }
}
