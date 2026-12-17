//! Interrupt remapping of an AMD IOMMU: every device of the scan has a table of its own (index =
//! vector), so a device can only raise the vectors the kernel entered for it; every other
//! requester's messages are aborted by its device table entry. There is no format that bypasses
//! the table (unlike VT-d's compatibility format).

use super::{hw, requester};
use core::sync::atomic::{AtomicU32, Ordering};

/// (requester id, its interrupt table) of every device with a table of its own.
static TABLES: spin::Mutex<alloc::vec::Vec<(u16, u64)>> = spin::Mutex::new(alloc::vec::Vec::new());
/// Per vector: the requester id + 1 whose table holds it (0 = none), for [`release`].
static OWNER: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];

/// Notes the table of `req` (while the device table is built).
pub(super) fn register(req: u16, table: u64) {
    TABLES.lock().push((req, table));
}

fn table_of(req: u16) -> Option<u64> {
    TABLES.lock().iter().find(|t| t.0 == req).map(|t| t.1)
}

/// Writes entry `index` of the table of `req` and invalidates the table on every unit; `false`
/// when there is no such table or a unit did not confirm.
fn write(req: u16, index: u8, value: u32) -> bool {
    let Some(t) = table_of(req) else { return false };
    let at = t + index as u64 * 4;
    // SAFETY: the table is a fresh identity-mapped kernel page (`build`); index < 256, 4 bytes each.
    unsafe { core::ptr::write_volatile(at as *mut u32, value) };
    super::super::flush_range(at, 4);
    super::unit::on_every_unit(&[hw::inval_irt(req)]).is_ok()
}

/// The message for `vector` of `bus:dev.func` to the core `apic`, after entering it in the device's
/// table: address = the interrupt window, data = the index (= vector). A device without a table, an
/// APIC id the entry cannot hold or an entry the unit did not confirm: the device gets a message
/// whose index 0 is never entered (aborted) – never one that bypasses the table.
pub(in super::super) fn message(bus: u8, dev: u8, func: u8, vector: u8, apic: u32) -> (u32, u32) {
    let req = requester(hw::devid(bus, dev, func));
    if hw::irte(vector, apic).is_some_and(|e| write(req, vector, e)) {
        OWNER[vector as usize].store(req as u32 + 1, Ordering::Relaxed);
        return hw::msi(vector, apic);
    }
    crate::kprintln!("[iommu] AMD-Vi interrupt remapping: vector {vector:#x} of {bus:02x}:{dev:02x}.{func} not entered (no table, APIC id {apic} or not confirmed) - the device keeps no message");
    (hw::msi(0, apic).0, 0)
}

/// The vector went back: its entry leaves the table that held it.
pub(in super::super) fn release(vector: u8) {
    let owner = OWNER[vector as usize].swap(0, Ordering::Relaxed);
    if owner != 0 {
        write((owner - 1) as u16, vector, 0);
    }
}

static HITS: AtomicU32 = AtomicU32::new(0);

fn on_check(_vector: u8) {
    HITS.fetch_add(1, Ordering::Relaxed);
}

/// The index the check's message carries: the check start feeds virtio-rng a file of 'H' bytes,
/// so the message data are 0x48484848 – index 0x048, fixed delivery.
const CHECK_INDEX: u8 = 0x48;

/// `iommu umleitung eigen|fremd` on an AMD IOMMU: virtio-rng writes into the interrupt window.
/// `eigen`: its table holds the index of the message – it arrives. `fremd`: the entry is not there
/// (a vector the device was not given) – the unit blocks it.
pub(in super::super) fn check(case: &str) -> alloc::string::String {
    use alloc::format;
    let Some((b, d, f)) = crate::drivers::virtio_rng::pci() else {
        return format!("iommu umleitung {case}: kein virtio-rng");
    };
    let req = requester(hw::devid(b, d, f));
    if OWNER[CHECK_INDEX as usize].load(Ordering::Relaxed) != 0 {
        return format!("iommu umleitung {case}: index {CHECK_INDEX:#x} belegt");
    }
    let Some(vector) = crate::msi::alloc(on_check) else { return format!("iommu umleitung {case}: kein vektor frei") };
    let apic = crate::apic::id();
    if case == "eigen" {
        write(req, CHECK_INDEX, hw::irte(vector, apic).unwrap_or(0));
    }
    let (hits0, faults0) = (HITS.load(Ordering::Relaxed), super::super::faults());
    let stray0 = crate::trap::STRAY.load(Ordering::Relaxed);
    let _ = crate::drivers::virtio_rng::write_to(hw::msi(CHECK_INDEX, apic).0 as u64, 4);
    let deadline = crate::arch::uptime_ms() + 300;
    while crate::arch::uptime_ms() < deadline && HITS.load(Ordering::Relaxed) == hits0 {
        crate::arch::pause();
    }
    super::super::report();
    let hits = HITS.load(Ordering::Relaxed) - hits0;
    let faults = super::super::faults() - faults0;
    let stray = crate::trap::STRAY.load(Ordering::Relaxed) - stray0;
    write(req, CHECK_INDEX, 0);
    crate::msi::free(vector);
    let verdict = match case {
        "eigen" if hits == 1 => " (ok)",
        "fremd" if hits == 0 && stray == 0 => " (ok: blockiert)",
        _ => " (FEHLER)",
    };
    format!("iommu umleitung {case} (amd-vi): nachrichten {hits}, fehler {faults}, verirrt {stray}{verdict}")
}
