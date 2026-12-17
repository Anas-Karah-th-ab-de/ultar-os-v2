//! Interrupt remapping (plan 4.2, finding K-02; [`ultar_iommu::irte`]): after the units translate,
//! every unit gets the same remapping table and switches remapping on with compatibility-format
//! messages **blocked** (CFI off). From then on `msi` programs messages in remappable format: the
//! device names a handle (= its vector), the table entry decides vector and target core and only
//! accepts messages carrying the device's own source id. A device can no longer raise a vector of
//! its choice; what it tries is blocked and recorded as a DMA fault (reason 0x20–0x26).
//!
//! Switched on only when every unit that is on offers it (ECAP.IR) and uses queued invalidation
//! (the interrupt entry cache can only be invalidated through the queue); otherwise it stays off
//! on all units and `sicherheit` says so. The kernel drives no IOAPIC line (INTx is polled), so
//! blocking the compatibility format takes nothing away.

use super::qi;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_iommu::irte;

/// Remapping is on at every unit that is on.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Physical address of the table (one page, shared by all units).
static TABLE: AtomicU64 = AtomicU64::new(0);
/// The bases of the units remapping is on at.
static UNITS: spin::Mutex<alloc::vec::Vec<u64>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Whether remapping is on (messages must use the remappable format).
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// AMD-Vi switched remapping on at every unit (`amd`): every device of the scan has its own table.
pub(super) fn mark_active() {
    ACTIVE.store(true, Ordering::Relaxed);
}

/// Switches remapping on at the units `bases` (all of them translate). Leaves it off everywhere
/// when one unit cannot (no ECAP.IR, no queue, no confirmation); a line says why.
pub(super) fn enable(bases: &[u64]) {
    if bases.is_empty() {
        return;
    }
    if let Some(&b) = bases.iter().find(|&&b| !irte::supported(super::rd64(b, super::ECAP))) {
        crate::kprintln!("[iommu] interrupt remapping: unit {b:#x} does not offer it (ECAP.IR) - off");
        return;
    }
    if let Some(&b) = bases.iter().find(|&&b| !qi::on(b)) {
        crate::kprintln!("[iommu] interrupt remapping: unit {b:#x} has no invalidation queue - off");
        return;
    }
    let Some(table) = super::zero_page() else {
        crate::kprintln!("[iommu] interrupt remapping: no memory for the table - off");
        return;
    };
    TABLE.store(table, Ordering::Relaxed);
    super::flush_range(table, 4096);
    let mut done = alloc::vec::Vec::new();
    for &b in bases {
        match enable_unit(b, table) {
            Ok(()) => done.push(b),
            Err(e) => {
                crate::kprintln!("[iommu] interrupt remapping: unit {b:#x}: {e} - off on every unit");
                for &d in &done {
                    super::gcmd(d, 0, irte::IRE);
                }
                return;
            }
        }
    }
    *UNITS.lock() = done;
    ACTIVE.store(true, Ordering::Relaxed);
    crate::kprintln!(
        "[iommu] interrupt remapping on at {} unit(s): {} entries, compatibility format blocked",
        bases.len(),
        irte::ENTRIES
    );
}

fn enable_unit(base: u64, table: u64) -> Result<(), &'static str> {
    super::wr64(base, irte::IRTA, irte::irta(table));
    super::gcmd(base, irte::SIRTP, 0);
    if !super::warte(base, irte::SIRTP) {
        return Err("table pointer not taken over (GSTS.IRTPS)");
    }
    qi::submit(base, &[ultar_iommu::qi::iec_global()])
        .unwrap_or(Err(ultar_iommu::inval::Unconfirmed::Ignored))
        .map_err(|_| "interrupt entry cache invalidation not confirmed")?;
    // remapping on, compatibility format off (CFI is persistent: clear it explicitly)
    super::gcmd(base, irte::IRE, irte::CFI);
    if !super::warte(base, irte::IRE) {
        return Err("remapping not enabled (GSTS.IRES)");
    }
    if super::rd32(base, super::GSTS) & irte::CFI != 0 {
        return Err("compatibility format stays allowed (GSTS.CFIS)");
    }
    Ok(())
}

/// Writes entry `handle` and invalidates it at every unit. `false` when a unit did not confirm
/// (the entry may still be cached as it was).
fn write(handle: u16, e: [u64; 2]) -> bool {
    let at = TABLE.load(Ordering::Relaxed) + handle as u64 * 16;
    // SAFETY: the table page belongs to the kernel (identity-mapped); `handle` < 256 keeps the
    // entry inside it. The high half first: the unit never sees a present entry with an old source.
    unsafe {
        core::ptr::write_volatile((at + 8) as *mut u64, e[1]);
        core::ptr::write_volatile(at as *mut u64, e[0]);
    }
    super::flush_range(at, 16);
    let units = UNITS.lock().clone();
    let mut ok = true;
    for b in units {
        let r = qi::submit(b, &[ultar_iommu::qi::iec_index(handle, 1)]);
        ok &= matches!(r, Some(Ok(())));
    }
    ok
}

/// The message for `vector` of the device `bus:dev.func` to the core `apic`: its entry is written
/// (bound to the device's source id) and the remappable address returned, with data 0. `None`
/// while remapping is off (the caller uses the plain format).
pub fn message(bus: u8, dev: u8, func: u8, vector: u8, apic: u32) -> Option<(u32, u32)> {
    if !active() {
        return None;
    }
    if super::amd::on() {
        return Some(super::amd::ir_message(bus, dev, func, vector, apic));
    }
    let handle = vector as u16;
    if !write(handle, irte::entry(vector, apic, irte::sid(bus, dev, func))) {
        crate::kprintln!("[iommu] interrupt remapping: entry {handle:#x} not confirmed - the device keeps no message");
        return Some((irte::msi_address(0), 0));
    }
    Some((irte::msi_address(handle), 0))
}

/// The vector went back to the pool: its entry is no longer present.
pub fn release(vector: u8) {
    if active() && super::amd::on() {
        super::amd::ir_release(vector);
    } else if active() {
        write(vector as u16, [0, 0]);
    }
}

/// One line for `sicherheit` and `/proc/ultar/iommu`.
pub fn text() -> &'static str {
    if active() && super::amd::on() {
        "an (amd-vi: tabelle je geraet, fremde vektoren gesperrt)"
    } else if active() {
        "an (fremde vektoren und altes format gesperrt)"
    } else {
        "aus"
    }
}

/// Messages the check vector received.
static HITS: AtomicU64 = AtomicU64::new(0);

fn on_check(_vector: u8) {
    HITS.fetch_add(1, Ordering::Relaxed);
}

/// Check of remapping in QEMU (console `iommu umleitung <eigen|fremd|alt>`, plan 4.2): virtio-rng
/// writes into the interrupt window as a device sending a message would.
/// * `eigen`: a check vector whose entry names virtio-rng: the message arrives (control).
/// * `fremd`: the handle of a vector the device was not given (entry not present): blocked,
///   recorded with reason 0x22 – a device cannot pick a vector of its own.
/// * `alt`: a message in compatibility format: blocked with reason 0x25 on hardware (CFI off).
///   QEMU's emulation lets it through (it neither honours CFI nor checks source ids); the kernel
///   acknowledges whatever vector it hits and goes on.
///
/// A blocked write leaves the device broken for the host – one `fremd` or `alt` per start.
pub fn check(case: &str) -> alloc::string::String {
    use alloc::format;
    if !active() {
        return format!("iommu umleitung {case}: umleitung aus");
    }
    if super::amd::on() {
        return super::amd::ir_check(case);
    }
    let Some(vector) = crate::msi::alloc(on_check) else { return format!("iommu umleitung {case}: kein vektor frei") };
    let apic = crate::apic::id();
    let Some((b, d, f)) = crate::drivers::virtio_rng::pci() else {
        crate::msi::free(vector);
        return format!("iommu umleitung {case}: kein virtio-rng");
    };
    let addr = match case {
        "eigen" => {
            write(vector as u16, irte::entry(vector, apic, irte::sid(b, d, f)));
            irte::msi_address(vector as u16) as u64
        }
        // the entry of the check vector stays empty (as every vector nobody was given)
        "fremd" => irte::msi_address(vector as u16) as u64,
        _ => 0xfee0_0000 | ((apic & 0xff) as u64) << 12,
    };
    let (hits0, faults0) = (HITS.load(Ordering::Relaxed), super::faults());
    let stray0 = crate::trap::STRAY.load(Ordering::Relaxed);
    let _ = crate::drivers::virtio_rng::write_to(addr, 4);
    let deadline = crate::arch::uptime_ms() + 300;
    while crate::arch::uptime_ms() < deadline && HITS.load(Ordering::Relaxed) == hits0 {
        crate::arch::pause();
    }
    super::report();
    let hits = HITS.load(Ordering::Relaxed) - hits0;
    let faults = super::faults() - faults0;
    let stray = crate::trap::STRAY.load(Ordering::Relaxed) - stray0;
    let reason = super::fault::last_reason();
    crate::msi::free(vector);
    let verdict = match case {
        "eigen" if hits == 1 => " (ok)",
        "fremd" if hits == 0 && faults >= 1 && reason == 0x22 => " (ok)",
        "alt" if hits == 0 && faults >= 1 && reason == 0x25 => " (ok: blockiert)",
        "alt" if hits == 0 && faults == 0 => " (vom emulator durchgelassen, kern laeuft weiter)",
        _ => " (FEHLER)",
    };
    format!("iommu umleitung {case}: nachrichten {hits}, fehler {faults} (grund {reason:#x}), verirrt {stray}{verdict}")
}
