//! AMD-Vi (AMD IOMMU, plan 4.3): the same protection as with VT-d on AMD machines. The firmware's
//! IVRS names the units and which devices each translates; the kernel gives every device of the
//! PCI scan a domain of its own (own domain id, own I/O page table with only its DMA buffers and the
//! unity regions the firmware names for it) and every other device id the shared domain with only
//! the unity regions. With interrupt remapping every device of the scan gets an interrupt table of
//! its own (index = vector) and every other device id's messages are aborted.
//!
//! Fail-closed as with VT-d: a device binds only when the unit that translates it switched on; a
//! device behind an alias that several devices of the scan share is locked (the unit cannot tell
//! them apart). The device table never holds an entry with V = 0 (that would let DMA pass
//! untranslated), and the firmware's exclusion range is cleared on every unit.
//!
//! The values written are `ultar_iommu::amd` (host-tested); the page tables are the shared
//! `ultar_iommu::table` in the AMD-Vi format, so `dma_alloc`/`dma_free`/`dma_map`/`dma_unmap`
//! work unchanged.

mod build;
mod irq;
mod unit;

pub(super) use irq::{check as ir_check, message as ir_message, release as ir_release};
pub(super) use unit::{event_interrupt, take_events};

use super::{State, ON, STATE};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_iommu::amd as hw;
use ultar_iommu::inval::Unconfirmed;

/// The kernel drives an AMD IOMMU (set before the tables are built: they use its format).
static MODE: AtomicBool = AtomicBool::new(false);
/// Physical address of the device table (shared by every unit).
static DEVTAB: AtomicU64 = AtomicU64::new(0);
/// The units as the IVRS names them (coverage, aliases) and whether each switched on.
static IVRS: spin::Mutex<alloc::vec::Vec<(hw::Unit, bool)>> = spin::Mutex::new(alloc::vec::Vec::new());
/// Devices locked because their requests carry an id that another device of the scan carries too.
static ALIAS_LOCKED: spin::Mutex<alloc::vec::Vec<u16>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Whether the kernel drives an AMD IOMMU.
pub(super) fn on() -> bool {
    MODE.load(Ordering::Relaxed)
}

/// The requester id `bus:dev.func` uses towards the unit that covers it (its alias, if any).
fn requester(devid: u16) -> u16 {
    IVRS.lock().iter().find(|(u, _)| u.covers(devid)).map_or(devid, |(u, _)| u.alias(devid))
}

/// Writes the device table entry of `devid` (the high words first: the entry becomes complete
/// with its first word).
fn write_dte(devid: u16, e: [u64; 4]) {
    let at = DEVTAB.load(Ordering::Relaxed) + devid as u64 * hw::DTE_BYTES;
    for i in (0..4u64).rev() {
        // SAFETY: the device table is 2 MiB of identity-mapped kernel pages (`build`); devid < 65536.
        unsafe { core::ptr::write_volatile((at + i * 8) as *mut u64, e[i as usize]) };
    }
    super::flush_range(at, hw::DTE_BYTES);
}

/// Reads the IVRS (`t`, the firmware's table) and switches the AMD IOMMU on: the counterpart of the
/// VT-d part of `iommu::init`. The outcome is kept in the same [`State`].
pub(super) fn init(t: u64, boot: &crate::efi::Boot, devs: &[crate::pci::PciDev]) {
    // SAFETY: `t` is the IVRS the firmware handed over; its length field is read first and the
    // slice ends there (at most 64 KiB – no IVRS is near that).
    let table = unsafe {
        let len = core::ptr::read_unaligned((t + 4) as *const u32).min(0x1_0000) as usize;
        core::slice::from_raw_parts(t as *const u8, len)
    };
    let ivrs = hw::parse(table);
    let units: alloc::vec::Vec<hw::Unit> = ivrs.units.into_iter().filter(|u| u.segment == 0).collect();
    if units.is_empty() {
        crate::kprintln!("[iommu] IVRS without a unit of segment 0 - no AMD-Vi: handled as a machine without an IOMMU");
        STATE.store(State::NoVtd as u8, Ordering::Relaxed);
        return;
    }
    // from here on an AMD IOMMU exists: whatever fails leaves the drivers locked (fail-closed)
    STATE.store(State::Failed as u8, Ordering::Relaxed);
    MODE.store(true, Ordering::Relaxed);
    let remap = units.iter().all(|u| u.ioapic);
    *IVRS.lock() = units.iter().cloned().map(|u| (u, false)).collect();
    let Some(built) = build::build(&ivrs.regions, boot, devs, remap) else {
        return;
    };
    DEVTAB.store(built.devtab, Ordering::Relaxed);
    // a table is in force: `dma_alloc` and friends enter buffers from here on (`dma::managed`)
    super::ROOT.store(built.devtab, Ordering::Relaxed);
    let mut ok = 0;
    for (i, u) in units.iter().enumerate() {
        match unit::enable(u, built.devtab, (&built.dids, &built.reqs)) {
            Ok(np) => {
                ok += 1;
                if np {
                    super::CACHING.store(true, Ordering::Relaxed);
                }
                if let Some(x) = IVRS.lock().get_mut(i) {
                    x.1 = true;
                }
            }
            Err(e) => crate::kprintln!("[iommu] AMD-Vi unit {:#x}: {e} - its devices stay locked", u.base),
        }
    }
    finish(units.len(), ok, remap, &built, devs);
}

/// The state after switching on, the interrupt remapping and the fault event, the boot lines.
fn finish(n: usize, ok: usize, remap: bool, built: &build::Built, devs: &[crate::pci::PciDev]) {
    let state = match ultar_iommu::outcome(n, ok) {
        ultar_iommu::Outcome::Complete => State::Complete,
        ultar_iommu::Outcome::Partial => State::Partial,
        ultar_iommu::Outcome::Failed => State::Failed,
    };
    ON.store(state == State::Complete, Ordering::Relaxed);
    STATE.store(state as u8, Ordering::Relaxed);
    if ok == 0 {
        return;
    }
    if remap && ok == n {
        super::ir::mark_active();
        crate::kprintln!("[iommu] AMD-Vi interrupt remapping on at {ok} unit(s): a table of {} entries per device, every other requester aborted", 1u32 << hw::IRT_LOG2);
    } else if !remap {
        crate::kprintln!("[iommu] AMD-Vi interrupt remapping off: the IVRS names no IOAPIC (the firmware does not describe interrupt requests)");
    }
    unit::arm(devs);
    print_units();
    super::domains::print_domains(built.own, built.edges, &built.ranges);
    crate::kprintln!(
        "[iommu] AMD-Vi: {ok}/{n} unit(s) on, DMA protection for {} RAM region(s) ({} unity region(s)) up to {} MiB ({}-level table){}",
        built.ram_n,
        built.unity,
        built.top_mib,
        hw::LEVELS,
        if state == State::Complete { "" } else { " - INCOMPLETE, devices of the units that are off get no driver" }
    );
}

/// One boot line per unit.
fn print_units() {
    for (u, on) in IVRS.lock().iter() {
        crate::kprintln!(
            "[iommu] AMD-Vi unit {:#x}: device {:02x}:{:02x}.{} ivhd {:#x} efr {:#x} devices {}{}{}{}",
            u.base,
            u.devid >> 8,
            (u.devid >> 3) & 0x1f,
            u.devid & 7,
            u.kind,
            unit::efr(u.base),
            u.ranges.len(),
            if u.all { " +all" } else { "" },
            if u.aliases.is_empty() { "" } else { " +aliases" },
            if *on { "" } else { " OFF" }
        );
    }
}

/// Why `bus:dev.func` must not get a driver on an AMD machine whose IOMMU is (partly) on.
pub(super) fn blocked(bus: u8, dev: u8, func: u8) -> Option<&'static str> {
    let id = hw::devid(bus, dev, func);
    if ALIAS_LOCKED.lock().contains(&id) {
        return Some("its DMA carries the id of another device (alias) - the AMD IOMMU cannot tell them apart (locked, fail-closed)");
    }
    match IVRS.lock().iter().find(|(u, _)| u.covers(id)) {
        Some((_, true)) => None,
        Some((_, false)) => Some("the AMD-Vi unit of this device did not switch on (locked, fail-closed)"),
        None => Some("no AMD-Vi unit covers this device (locked, fail-closed)"),
    }
}

/// Invalidates every page of `domain` on every unit that is on (after a page left the table, or
/// after entering one where a unit caches not-present entries).
pub(super) fn flush_domain(domain: u16) -> Result<(), Unconfirmed> {
    unit::on_every_unit(&[hw::inval_domain(domain)])
}

/// Where the device table entry of `d`, a device plugged in later, lies and what it says. `None`: no memory, or
/// its requests carry the id of another device (the unit could not tell them apart: no driver).
pub(super) fn entry_for(d: &super::Domain) -> Option<(u64, [u64; 4])> {
    let id = hw::devid(d.bus, d.dev, d.func);
    if requester(id) != id {
        return None;
    }
    let irq = if super::ir::active() {
        let t = super::zero_page()?;
        irq::register(id, t);
        hw::Interrupts::Remap(t)
    } else {
        hw::Interrupts::Pass
    };
    Some((DEVTAB.load(Ordering::Relaxed) + id as u64 * hw::DTE_BYTES, hw::dte(Some((d.slpt, hw::LEVELS)), d.did, irq)))
}

/// Has every unit drop what it cached of the device behind the device table entry at `at` (its entry, its
/// interrupt table) and the pages of the domains `dids`.
pub(super) fn flush_device(at: u64, dids: [u16; 2]) -> Result<(), Unconfirmed> {
    let id = ((at - DEVTAB.load(Ordering::Relaxed)) / hw::DTE_BYTES) as u16;
    unit::on_every_unit(&[hw::inval_dte(id), hw::inval_irt(id), hw::inval_domain(dids[0]), hw::inval_domain(dids[1])])
}

/// The status of every unit and the events since the last look (after the drivers started and
/// after `iommu probe`).
pub(super) fn report() {
    unit::report();
    super::fault::poll();
}
