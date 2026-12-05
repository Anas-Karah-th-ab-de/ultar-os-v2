//! IOMMU (Intel VT-d): DMA-Umleitung. Ohne sie darf jedes Gerät per Bus-Master in jeden physischen
//! Speicher schreiben – der klassische Angriff eines bösartigen oder fehlerhaften Geräts (auch über
//! Modem-/Chip-Firmware). Mit VT-d übersetzt eine Hardware-Einheit jede Geräte-Adresse über
//! Seitentabellen; was dort nicht abgebildet ist, löst einen Fehler aus statt eines Zugriffs.
//!
//! Stufe 1 (hier): eine gemeinsame zweite Übersetzungsebene bildet **nur den Arbeitsspeicher der
//! Firmware-Karte** 1:1 ab (plus die RMRR-Bereiche der Firmware) und sonst nichts. Damit laufen
//! alle Treiber unverändert weiter (ihre DMA-Puffer liegen im RAM), aber kein Gerät erreicht mehr
//! Firmware, SMRAM, MMIO-Register anderer Geräte oder Speicherlöcher. Jedes Gerät bekommt denselben
//! Bereich (Standard-Domäne): **ein Gerät erreicht damit noch den RAM des Kerns und anderer
//! Geräte.** Eine eigene Domäne je Gerät mit nur seinen Puffern ist Stufe 2
//! (docs/integration/iommu.md).
//!
//! Fail-closed: hat die Maschine VT-d, bekommt ein Gerät nur dann einen Treiber, wenn die Einheit,
//! die es übersetzt (DRHD-Geräte-Scopes bzw. INCLUDE_PCI_ALL), eingeschaltet ist ([`dma_blocked`]).
//! "Schutz an" ([`active`]) gilt nur, wenn jede Einheit übersetzt.
//!
//! Unterbrechungs-Umleitung bleibt aus: die MSI (`msi`) behalten das einfache Format. Nur die
//! DMA-Umleitung wird eingeschaltet.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

// VT-d-Register (Spec §10.4), Offsets ab der Einheiten-Basis
const VER: u64 = 0x00;
const CAP: u64 = 0x08;
const ECAP: u64 = 0x10;
const GCMD: u64 = 0x18;
const GSTS: u64 = 0x1c;
const RTADDR: u64 = 0x20;
const CCMD: u64 = 0x28;
const FSTS: u64 = 0x34;
/// Protected Memory Enable (Spec §10.4.16): the firmware's pre-boot DMA protection ranges.
const PMEN: u64 = 0x64;

// GCMD/GSTS-Bits
const TE: u32 = 1 << 31; // Translation Enable
const SRTP: u32 = 1 << 30; // Set Root Table Pointer
const TES: u32 = 1 << 31; // Translation Enable Status
const RTPS: u32 = 1 << 30; // Root Table Pointer Status

static ON: AtomicBool = AtomicBool::new(false);
/// Phys. Adresse der gemeinsamen Wurzeltabelle (einmal gebaut, von allen Einheiten genutzt).
static ROOT: AtomicU64 = AtomicU64::new(0);
/// The outcome of `init` as [`State`] (see there); read by the driver binding and `sicherheit`.
static STATE: AtomicU8 = AtomicU8::new(State::NoVtd as u8);

/// What the kernel knows about DMA protection after [`init`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum State {
    /// The machine reports no VT-d (no DMAR, no unit): nothing to switch on. Drivers run
    /// unprotected, and `sicherheit` says so.
    NoVtd = 0,
    /// Switched off on request of a remote test (`noiommu`).
    Off = 1,
    /// VT-d is there, but the tables could not be built (memory, address width): **fail-closed**,
    /// no PCI driver binds a device.
    Failed = 2,
    /// Some units switched on, others not: **fail-closed for the devices behind the units that
    /// stay off**, protected for the rest.
    Partial = 3,
    /// Every unit translates. [`active`] is true only here.
    Complete = 4,
}

impl State {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Off,
            2 => Self::Failed,
            3 => Self::Partial,
            4 => Self::Complete,
            _ => Self::NoVtd,
        }
    }
}

/// A device scope of a DRHD (VT-d specification 8.3.1): which PCI devices a unit translates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scope {
    /// One endpoint (type 1).
    Device { bus: u8, dev: u8, func: u8 },
    /// A bridge and everything behind it (type 2): the bus range it forwards.
    Bridge { first: u8, last: u8 },
}

/// One remapping unit as the DMAR describes it, and whether it switched on.
struct Unit {
    base: u64,
    /// DRHD flag INCLUDE_PCI_ALL: every device no other unit names.
    include_all: bool,
    /// PCI segment of the unit; the kernel drives segment 0 only.
    segment: u16,
    scopes: alloc::vec::Vec<Scope>,
    on: bool,
}

/// The units in DMAR order, filled by [`init`].
static UNITS: spin::Mutex<alloc::vec::Vec<Unit>> = spin::Mutex::new(alloc::vec::Vec::new());
/// Registerbasis der ersten Einheit (für die Fehlerstatus-Abfrage).
static BASE0: AtomicU64 = AtomicU64::new(0);

fn rd32(base: u64, off: u64) -> u32 {
    // SAFETY: `base` ist die von der DMAR-Tabelle genannte, identisch und ungepuffert abgebildete
    // Registerseite der VT-d-Einheit; ausgerichteter 32-Bit-Zugriff.
    unsafe { core::ptr::read_volatile((base + off) as *const u32) }
}
fn rd64(base: u64, off: u64) -> u64 {
    // SAFETY: `base` is the identity-mapped, uncached register page of the VT-d unit the DMAR names; aligned access.
    unsafe { core::ptr::read_volatile((base + off) as *const u64) }
}
fn wr32(base: u64, off: u64, v: u32) {
    // SAFETY: `base` is the identity-mapped, uncached register page of the VT-d unit the DMAR names; aligned access.
    unsafe { core::ptr::write_volatile((base + off) as *mut u32, v) }
}
fn wr64(base: u64, off: u64, v: u64) {
    // SAFETY: `base` is the identity-mapped, uncached register page of the VT-d unit the DMAR names; aligned access.
    unsafe { core::ptr::write_volatile((base + off) as *mut u64, v) }
}

fn zero_page() -> Option<u64> {
    let p = crate::mem::alloc_page_kernel()?;
    // SAFETY: frisch zugeteilte, identisch abgebildete Seite; auf null setzen vor Gebrauch.
    unsafe { core::ptr::write_bytes(p as *mut u8, 0, 4096) };
    Some(p)
}

const MIB2: u64 = 2 << 20;

/// Maps the 2-MiB page that holds `gpa` 1:1 (read and write) into the table at `root`.
fn map_2m(root: u64, levels: u32, gpa: u64) -> Option<()> {
    // Index einer Adresse auf Ebene `lvl` (1 = unterste 4-KiB-Ebene). 2-MiB-Seiten sitzen auf Ebene 2.
    let idx = |gpa: u64, lvl: u32| (gpa >> (12 + 9 * (lvl - 1))) & 0x1ff;
    // Von der Wurzel (Ebene = levels) bis Ebene 3 hinabsteigen, Tabellen bei Bedarf anlegen.
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > 2 {
        let e = tbl + idx(gpa, lvl) * 8;
        // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
        let mut ent = unsafe { core::ptr::read_volatile(e as *const u64) };
        if ent & 1 == 0 {
            let next = zero_page()?;
            ent = next | 0b11; // Lesen+Schreiben, zeigt auf nächste Tabelle
            // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
            unsafe { core::ptr::write_volatile(e as *mut u64, ent) };
        }
        tbl = ent & 0x000f_ffff_ffff_f000;
        lvl -= 1;
    }
    // Ebene 2: 2-MiB-Großseite (PS = Bit 7), Lesen+Schreiben, 1:1
    let e = tbl + idx(gpa, 2) * 8;
    // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
    unsafe { core::ptr::write_volatile(e as *mut u64, (gpa & !(MIB2 - 1)) | (1 << 7) | 0b11) };
    Some(())
}

/// Builds the shared second-level table: the working memory of the firmware map (`ram`: the
/// regions [`ram_regions`] lists, as inclusive byte ranges) with 2-MiB pages, read and write, and
/// the reserved regions the firmware names for its devices (`reserved`, see [`reserved_regions`]).
/// Holes between the regions, MMIO and memory the firmware marks unusable stay unmapped: a device
/// that reaches for them faults. `levels` = depth of the table (3 at 39 bits, 4 at 48 bits).
/// Returns the root (phys). The 2-MiB granularity rounds every region out to its page edges.
fn build_slpt(ram: &[(u64, u64)], levels: u32, reserved: &[(u64, u64)]) -> Option<u64> {
    let root = zero_page()?;
    let limit = 1u64 << (12 + 9 * levels);
    for &(first, last) in ram.iter().chain(reserved) {
        let mut gpa = first & !(MIB2 - 1);
        while gpa <= last && gpa < limit {
            map_2m(root, levels, gpa)?;
            gpa += MIB2;
        }
    }
    Some(root)
}

/// At most this many regions of the firmware map go into the table (the map of a PC has a few dozen).
const MAX_RAM: usize = 256;

/// The working memory of the firmware map as inclusive `(first, last)` byte ranges: the kinds
/// [`crate::mem::top`] counts (loader, boot services, conventional, runtime services, ACPI), i.e.
/// every page a driver's DMA buffer can lie in – not reserved memory, not the unusable kind, not
/// MMIO, not the holes between them.
fn ram_regions(boot: &crate::efi::Boot, out: &mut [(u64, u64); MAX_RAM]) -> usize {
    let mut n = 0;
    for d in boot.regions().filter(|d| matches!(d.typ, 1..=7 | 9 | 10)) {
        if d.pages == 0 {
            continue;
        }
        if n == MAX_RAM {
            crate::kprintln!("[iommu] firmware map has more than {MAX_RAM} regions - the rest stays unmapped");
            break;
        }
        out[n] = (d.phys, d.phys + d.pages * crate::mem::PAGE - 1);
        n += 1;
    }
    n
}

/// The reserved memory regions of the DMAR table (RMRR, VT-d specification 8.4): memory outside
/// the usable RAM that a device of the main board keeps using by DMA – the graphics chip its
/// stolen memory, USB controllers the firmware's keyboard emulation. The specification requires
/// them to stay reachable 1:1; without them the graphics chip's firmware loader read nothing
/// (Beelink: "production key check failed"). Returned as (first, last) byte addresses.
fn reserved_regions(t: u64) -> ([(u64, u64); 8], usize) {
    // SAFETY: `t` is the DMAR table the firmware handed over; read only inside its own length.
    let len = unsafe { core::ptr::read_unaligned((t + 4) as *const u32) } as u64;
    let mut out = [(0u64, 0u64); 8];
    let mut n = 0usize;
    let mut off = 48u64;
    while off + 4 <= len && n < out.len() {
        // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
        let typ = unsafe { core::ptr::read_unaligned((t + off) as *const u16) };
        // SAFETY: as above.
        let slen = unsafe { core::ptr::read_unaligned((t + off + 2) as *const u16) } as u64;
        if slen == 0 {
            break;
        }
        if typ == 1 && slen >= 24 && off + 24 <= len {
            // RMRR: reserved u16, segment u16, base u64 (off+8), limit u64 (off+16, inclusive)
            // SAFETY: as above; the structure is at least 24 bytes long.
            let first = unsafe { core::ptr::read_unaligned((t + off + 8) as *const u64) };
            // SAFETY: as above.
            let last = unsafe { core::ptr::read_unaligned((t + off + 16) as *const u64) };
            if last > first {
                out[n] = (first, last);
                n += 1;
            }
        }
        off += slen;
    }
    (out, n)
}

/// Baut Wurzel- und Kontexttabelle: **jede** Bus/Gerät/Funktion zeigt auf die gemeinsame zweite
/// Ebene (Standard-Domäne 1). `aw` = Adressbreiten-Feld der Kontexteinträge (001=39, 010=48 Bit).
fn build_root(slpt: u64, aw: u64) -> Option<u64> {
    let ctx = zero_page()?; // eine Kontexttabelle, von allen Bussen geteilt (256 Einträge)
    for d in 0..256u64 {
        // Kontexteintrag: present | TT=00 (nur zweite Ebene) | SLPTPTR; obere 64: DID=1 | AW
        // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
        unsafe {
            core::ptr::write_volatile((ctx + d * 16) as *mut u64, slpt | 1);
            core::ptr::write_volatile((ctx + d * 16 + 8) as *mut u64, (1u64 << 8) | aw);
        }
    }
    let root = zero_page()?;
    for b in 0..256u64 {
        // Wurzeleintrag je Bus: present | Zeiger auf die (geteilte) Kontexttabelle
        // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
        unsafe { core::ptr::write_volatile((root + b * 16) as *mut u64, ctx | 1) };
    }
    Some(root)
}

/// Turns off the protected memory ranges the firmware may have set for its own DMA protection
/// (DMAR flag "DMA control opt-in", CAP.PLMR/PHMR): while they are on, devices reach none of the
/// memory inside them – with translation on or off.
///
/// `Ok(true)`: the ranges were on and are off now. `Ok(false)`: the unit has none, or they were
/// off already. `Err`: the unit did not confirm the switch-off in time (PMEN.PRS stays set) – the
/// ranges may still be in force, the caller must not report protection as set up.
fn pmr_off(base: u64) -> Result<bool, &'static str> {
    let cap = rd64(base, CAP);
    if cap & (0b11 << 5) == 0 || rd32(base, PMEN) & (1 << 31) == 0 {
        return Ok(false);
    }
    wr32(base, PMEN, 0);
    for _ in 0..100_000 {
        if rd32(base, PMEN) & 1 == 0 {
            return Ok(true);
        }
        crate::arch::pause();
    }
    Err("firmware protected memory ranges did not switch off (PMEN.PRS stays set)")
}

/// The firmware's protected memory ranges off on every unit (also when the IOMMU stays off).
pub fn protection_ranges_off(rsdp: u64) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::apic::find_table(rsdp, b"DMAR") }) else { return };
    let (bases, n, _) = units(t);
    for &base in &bases[..n] {
        match pmr_off(base) {
            Ok(true) => crate::kprintln!("[iommu] unit {base:#x}: firmware protected memory ranges off"),
            Ok(false) => {}
            Err(e) => crate::kprintln!("[iommu] unit {base:#x}: {e}"),
        }
    }
    STATE.store(State::Off as u8, Ordering::Relaxed);
}

fn warte(base: u64, bit: u32) -> bool {
    for _ in 0..100_000 {
        if rd32(base, GSTS) & bit != 0 {
            return true;
        }
        crate::arch::pause();
    }
    false
}

/// Eine VT-d-Einheit einschalten: Wurzeltabelle setzen, Zwischenspeicher leeren, Übersetzung an.
fn enable_unit(base: u64) -> Result<(), &'static str> {
    let root = ROOT.load(Ordering::Relaxed);
    // a unit whose firmware ranges stay on is not in a known state: treat it as not switched on
    if pmr_off(base)? {
        crate::kprintln!("[iommu] unit {base:#x}: firmware protected memory ranges off");
    }
    // a unit without coherent page walks (ECAP.C = 0) reads the tables from memory, not the caches
    if rd64(base, ECAP) & 1 == 0 {
        // SAFETY: ring 0; writes back and invalidates the caches, nothing else.
        unsafe { core::arch::asm!("wbinvd") };
    }
    // write buffer flush where the unit needs it (CAP.RWBF)
    if rd64(base, CAP) & (1 << 4) != 0 {
        wr32(base, GCMD, 1 << 27);
        for _ in 0..100_000 {
            if rd32(base, GSTS) & (1 << 27) == 0 {
                break;
            }
            crate::arch::pause();
        }
    }
    // Wurzeltabelle (Legacy-Format, nicht erweitert)
    wr64(base, RTADDR, root);
    wr32(base, GCMD, SRTP);
    if !warte(base, RTPS) {
        return Err("root table not taken over");
    }
    // Kontext-Zwischenspeicher global leeren (CCMD: ICC=Bit63, CIRG global=01b in Bit 62:61)
    wr64(base, CCMD, 1u64 << 63 | 1u64 << 61);
    for _ in 0..100_000 {
        if rd64(base, CCMD) & (1 << 63) == 0 {
            break;
        }
        crate::arch::pause();
    }
    // IOTLB global leeren (Register-Offset aus ECAP.IRO, Bit 63 IVT, global=01b in Bit 61:60)
    let iro = ((rd64(base, ECAP) >> 8) & 0x3ff) * 16;
    wr64(base, iro + 8, 1u64 << 63 | 1u64 << 60);
    for _ in 0..100_000 {
        if rd64(base, iro + 8) & (1 << 63) == 0 {
            break;
        }
        crate::arch::pause();
    }
    // Übersetzung einschalten
    wr32(base, GCMD, TE);
    if !warte(base, TES) {
        return Err("translation not enabled");
    }
    Ok(())
}

/// The register bases of the DMAR's remapping units (at most 8), their number and the
/// capability register of the first one. Fills [`UNITS`] with each unit's device scopes.
fn units(t: u64) -> ([u64; 8], usize, u64) {
    // SAFETY: `t` ist die von der Firmware übergebene DMAR-Tabelle; gelesen wird nur innerhalb
    // ihrer eigenen Länge.
    let len = unsafe { core::ptr::read_unaligned((t + 4) as *const u32) } as u64;

    // Erste Einheit lesen, um Fähigkeiten (Adressbreite, Registerbasis) zu bestimmen.
    // DMAR-Kopf 48 Byte, dann Remapping-Strukturen: Typ u16, Länge u16; Typ 0 = DRHD.
    let mut off = 48u64;
    let mut first_cap = 0u64;
    let mut bases = [0u64; 8];
    let mut n = 0usize;
    let mut units = UNITS.lock();
    units.clear();
    while off + 4 <= len && n < bases.len() {
        // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
        let typ = unsafe { core::ptr::read_unaligned((t + off) as *const u16) };
        let slen = unsafe { core::ptr::read_unaligned((t + off + 2) as *const u16) } as u64;
        if slen == 0 {
            break;
        }
        if typ == 0 && slen >= 16 && off + slen <= len {
            // DRHD: Flags u8 (off+4), reserviert u8, Segment u16 (off+6), Registerbasis u64 (off+8),
            // danach die Geräte-Scopes bis zum Ende der Struktur
            // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
            let flags = unsafe { core::ptr::read_unaligned((t + off + 4) as *const u8) };
            let segment = unsafe { core::ptr::read_unaligned((t + off + 6) as *const u16) };
            let base = unsafe { core::ptr::read_unaligned((t + off + 8) as *const u64) };
            if base != 0 {
                crate::paging::map_identity(base & !0xfff, (base & !0xfff) + 0x1000, true);
                if first_cap == 0 {
                    first_cap = rd64(base, CAP);
                }
                bases[n] = base;
                n += 1;
                units.push(Unit { base, include_all: flags & 1 != 0, segment, scopes: scopes(t + off + 16, t + off + slen), on: false });
            }
        }
        off += slen;
    }
    (bases, n, first_cap)
}

/// The device scopes between `from` and `to` (VT-d specification 8.3.1): type u8, length u8,
/// flags u8, reserved u8, enumeration id u8, start bus u8, then (device, function) pairs that lead
/// from the start bus through bridges to the device. Only PCI endpoints (1) and sub-hierarchies (2)
/// matter for DMA; IOAPIC, HPET and ACPI namespace devices are skipped.
fn scopes(from: u64, to: u64) -> alloc::vec::Vec<Scope> {
    let mut out = alloc::vec::Vec::new();
    let mut off = from;
    while off + 6 <= to {
        // SAFETY: reads inside the DRHD structure of the firmware DMAR table, bounded by `to`.
        let (typ, slen) = unsafe { (core::ptr::read_unaligned(off as *const u8), core::ptr::read_unaligned((off + 1) as *const u8) as u64) };
        if slen < 6 || off + slen > to {
            break;
        }
        if typ == 1 || typ == 2 {
            // SAFETY: as above.
            let mut bus = unsafe { core::ptr::read_unaligned((off + 5) as *const u8) };
            let pairs = (slen - 6) / 2;
            let mut path = (0u8, 0u8);
            for i in 0..pairs {
                // SAFETY: as above; the pair lies inside the scope's own length.
                let (d, f) = unsafe { (core::ptr::read_unaligned((off + 6 + i * 2) as *const u8), core::ptr::read_unaligned((off + 7 + i * 2) as *const u8)) };
                if i > 0 {
                    // the previous pair is a bridge: continue on its secondary bus
                    bus = crate::pci::read8(bus, path.0, path.1, 0x19);
                }
                path = (d, f);
            }
            if pairs > 0 {
                out.push(if typ == 1 {
                    Scope::Device { bus, dev: path.0, func: path.1 }
                } else {
                    let (first, last) = (crate::pci::read8(bus, path.0, path.1, 0x19), crate::pci::read8(bus, path.0, path.1, 0x1a));
                    Scope::Bridge { first, last: last.max(first) }
                });
            }
        }
        off += slen;
    }
    out
}

/// The unit (index into [`UNITS`]) that translates the device `bus:dev.func` of segment 0: the one
/// that names it (endpoint, or the bridge in front of it), otherwise the INCLUDE_PCI_ALL unit.
fn owner(units: &[Unit], bus: u8, dev: u8, func: u8) -> Option<usize> {
    let named = units.iter().position(|u| {
        u.segment == 0
            && u.scopes.iter().any(|s| match *s {
                Scope::Device { bus: b, dev: d, func: f } => (b, d, f) == (bus, dev, func),
                Scope::Bridge { first, last } => (first..=last).contains(&bus),
            })
    });
    named.or_else(|| units.iter().position(|u| u.segment == 0 && u.include_all))
}

/// DMAR lesen, zweite Ebene und Wurzeltabelle bauen, alle Einheiten einschalten. Nach `pci::scan`,
/// vor `bind_all` (bevor Treiber mit DMA beginnen). The firmware map (`boot`) says which memory
/// the devices may reach. The outcome is kept as [`State`]: the driver binding asks
/// [`dma_blocked`] for every device, so a device whose unit did not switch on gets no driver.
pub fn init(rsdp: u64, boot: &crate::efi::Boot) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::apic::find_table(rsdp, b"DMAR") }) else {
        crate::kprintln!("[iommu] no DMAR - no DMA protection (no VT-d): every device reaches all memory");
        STATE.store(State::NoVtd as u8, Ordering::Relaxed);
        return;
    };
    let (bases, n, first_cap) = units(t);
    if n == 0 {
        crate::kprintln!("[iommu] DMAR without a unit - no VT-d: every device reaches all memory");
        STATE.store(State::NoVtd as u8, Ordering::Relaxed);
        return;
    }
    // from here on VT-d exists: whatever fails below leaves the drivers locked (fail-closed)
    STATE.store(State::Failed as u8, Ordering::Relaxed);
    // Adressbreite aus SAGAW (CAP Bit 9 = 39 Bit/3 Ebenen, Bit 10 = 48 Bit/4 Ebenen) wählen
    let sagaw = (first_cap >> 8) & 0x1f;
    let (levels, aw) = if sagaw & (1 << 1) != 0 {
        (3u32, 0b001u64)
    } else if sagaw & (1 << 2) != 0 {
        (4u32, 0b010u64)
    } else {
        crate::kprintln!("[iommu] no supported address width (SAGAW {sagaw:#x}) - DMA drivers stay locked");
        return;
    };
    let (reserved, reserved_n) = reserved_regions(t);
    for (first, last) in &reserved[..reserved_n] {
        crate::kprintln!("[iommu] reserved region {first:#x}..={last:#x} stays reachable (RMRR)");
    }
    let mut ram = [(0u64, 0u64); MAX_RAM];
    let ram_n = ram_regions(boot, &mut ram);
    let Some(slpt) = build_slpt(&ram[..ram_n], levels, &reserved[..reserved_n]) else {
        crate::kprintln!("[iommu] no memory for page tables - DMA drivers stay locked");
        return;
    };
    let Some(root) = build_root(slpt, aw) else {
        crate::kprintln!("[iommu] no memory for the root table - DMA drivers stay locked");
        return;
    };
    ROOT.store(root, Ordering::Relaxed);
    let mut ok = 0;
    for (i, &base) in bases[..n].iter().enumerate() {
        match enable_unit(base) {
            Ok(()) => {
                ok += 1;
                if let Some(u) = UNITS.lock().get_mut(i) {
                    u.on = true;
                }
            }
            Err(e) => crate::kprintln!("[iommu] unit {base:#x}: {e} - its devices stay locked"),
        }
    }
    // protection counts as on only when every unit translates
    ON.store(ok == n, Ordering::Relaxed);
    STATE.store(if ok == n { State::Complete } else { State::Partial } as u8, Ordering::Relaxed);
    BASE0.store(bases[0], Ordering::Relaxed);
    {
        let units = UNITS.lock();
        for u in units.iter() {
            crate::kprintln!(
                "[iommu] unit {:#x}: cap {:#x} ecap {:#x} segment {} scopes {}{}{}",
                u.base,
                rd64(u.base, CAP),
                rd64(u.base, ECAP),
                u.segment,
                u.scopes.len(),
                if u.include_all { " +all" } else { "" },
                if u.on { "" } else { " OFF" }
            );
        }
    }
    let ver = rd32(bases[0], VER);
    crate::kprintln!(
        "[iommu] VT-d {}.{}: {ok}/{n} unit(s) on, DMA protection for {} RAM region(s) up to {} MiB ({}-level table){}",
        (ver >> 4) & 0xf,
        ver & 0xf,
        ram_n,
        crate::mem::top(boot) >> 20,
        levels,
        if ok == n { "" } else { " - INCOMPLETE, devices of the units that are off get no driver" }
    );
}

/// The state of DMA protection after [`init`].
pub fn state() -> State {
    State::from_u8(STATE.load(Ordering::Relaxed))
}

/// Why the device `bus:dev.func` must not get a driver (its DMA would run unprotected although the
/// machine has VT-d), or `None` when it may bind. Fail-closed: with VT-d present, a device binds
/// only when the unit that translates it is on. Without VT-d (or off for a test) nothing is locked
/// – the machine has no protection to lose, and `sicherheit` reports that.
pub fn dma_blocked(bus: u8, dev: u8, func: u8) -> Option<&'static str> {
    match state() {
        State::NoVtd | State::Off => None,
        State::Failed => Some("DMA protection could not be set up although the machine has VT-d (locked, fail-closed)"),
        State::Partial | State::Complete => {
            let units = UNITS.lock();
            match owner(&units, bus, dev, func) {
                Some(i) if units[i].on => None,
                Some(_) => Some("the VT-d unit of this device did not switch on (locked, fail-closed)"),
                None => Some("no VT-d unit covers this device (locked, fail-closed)"),
            }
        }
    }
}

/// One line for `sicherheit`: how far the DMA protection reaches.
pub fn state_text() -> &'static str {
    match state() {
        State::NoVtd => "keine (kein vt-d auf diesem geraet)",
        State::Off => "aus (ferntest noiommu)",
        State::Failed => "fehlgeschlagen - dma-geraete gesperrt",
        State::Partial => "teilweise - geraete abgeschalteter einheiten gesperrt",
        State::Complete => "an",
    }
}

/// After the drivers started: a DMA fault the units recorded (source device, address, reason), so a
/// device that fails behind the IOMMU says why.
pub fn report() {
    let base = BASE0.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let cap = rd64(base, CAP);
    let fro = ((cap >> 24) & 0x3ff) * 16;
    let records = ((cap >> 40) & 0xff) + 1;
    crate::kprintln!("[iommu] fault status {:#x}", rd32(base, FSTS));
    for i in 0..records.min(8) {
        let hi = rd64(base, fro + i * 16 + 8);
        if hi & (1 << 63) == 0 {
            continue;
        }
        let lo = rd64(base, fro + i * 16);
        let sid = hi & 0xffff;
        crate::kprintln!(
            "[iommu] fault {i}: device {:02x}:{:02x}.{} address {:#x} reason {:#x} {}",
            sid >> 8,
            (sid >> 3) & 0x1f,
            sid & 7,
            lo & !0xfff,
            (hi >> 32) & 0xff,
            if hi & (1 << 62) != 0 { "read" } else { "write" }
        );
    }
}

/// Ob der DMA-Schutz vollständig aktiv ist – jede Einheit übersetzt (für Protokoll/Selbsttest).
pub fn active() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Fehlerstatus der ersten Einheit (FSTS; Bit 1 = Primary Pending Fault, Bit 0 = Fault Overflow).
/// 0 = kein gemeldeter DMA-Fehler. Für Protokoll/Selbsttest.
pub fn fault_status() -> u32 {
    let base = BASE0.load(Ordering::Relaxed);
    if base == 0 {
        return 0;
    }
    rd32(base, FSTS)
}
