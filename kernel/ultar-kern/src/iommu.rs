//! IOMMU (Intel VT-d): DMA-Umleitung. Ohne sie darf jedes Gerät per Bus-Master in jeden physischen
//! Speicher schreiben – der klassische Angriff eines bösartigen oder fehlerhaften Geräts (auch über
//! Modem-/Chip-Firmware). Mit VT-d übersetzt eine Hardware-Einheit jede Geräte-Adresse über
//! Seitentabellen; was dort nicht abgebildet ist, löst einen Fehler aus statt eines Zugriffs.
//!
//! Stufe 1 (hier): die zweite Übersetzungsebene bildet **nur den Arbeitsspeicher der Firmware-Karte**
//! 1:1 ab (plus die RMRR-Bereiche der Firmware) und sonst nichts – mit 2-MiB-Seiten nur dort, wo der
//! ganze 2-MiB-Block in einem Bereich liegt, an unausgerichteten Rändern mit 4-KiB-Seiten
//! (Rechnung: `ultar-iommu`, host-getestet). Damit laufen alle Treiber unverändert weiter (ihre
//! DMA-Puffer liegen im RAM), aber kein Gerät erreicht Firmware, SMRAM, MMIO-Register anderer Geräte
//! oder Speicherlöcher. Jedes Gerät des PCI-Scans hat eine **eigene Domäne** (eigene Domain-ID im
//! Kontexteintrag, eigene Seitentabelle); alle übrigen Requester-IDs teilen die Domäne 1. **Noch
//! bildet jede Domäne denselben RAM ab: ein Gerät erreicht damit noch den RAM des Kerns und anderer
//! Geräte.** Nur seine Puffer je Domäne ist Stufe 2 (docs/integration/iommu.md, OFFEN-PLAN 7.12).
//!
//! Fail-closed: hat die Maschine VT-d, bekommt ein Gerät nur dann einen Treiber, wenn die Einheit,
//! die es übersetzt (DRHD-Geräte-Scopes bzw. INCLUDE_PCI_ALL), eingeschaltet ist ([`dma_blocked`]).
//! "Schutz an" ([`active`]) gilt nur, wenn jede Einheit übersetzt.
//!
//! Unterbrechungs-Umleitung bleibt aus: die MSI (`msi`) behalten das einfache Format. Nur die
//! DMA-Umleitung wird eingeschaltet.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

mod dmar;
use dmar::{owner, reserved_regions, units};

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
/// At most this many units are switched on; a DMAR that names more makes the state
/// [`State::Partial`] (the units above stay off, their devices get no driver), never complete.
const MAX_UNITS: usize = 64;

/// A device with a domain of its own: requester id, domain id, root of its second-level table.
struct Domain {
    bus: u8,
    dev: u8,
    func: u8,
    did: u16,
    slpt: u64,
}

/// The per-device domains [`init`] built, in scan order.
static DOMAINS: spin::Mutex<alloc::vec::Vec<Domain>> = spin::Mutex::new(alloc::vec::Vec::new());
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

use ultar_iommu::{Page, PageSize};

/// Writes one identity page (4 KiB on level 1 or 2 MiB on level 2), read and write, into the
/// table at `root`; intermediate tables are made as needed. A 4 KiB page inside a 2 MiB page that
/// is already there is covered and left alone ([`ultar_iommu::normalize`] keeps the ranges apart,
/// so this does not happen with the tables [`build_slpt`] builds).
fn map(root: u64, levels: u32, page: Page) -> Option<()> {
    // Index einer Adresse auf Ebene `lvl` (1 = unterste 4-KiB-Ebene). 2-MiB-Seiten sitzen auf Ebene 2.
    let idx = |gpa: u64, lvl: u32| (gpa >> (12 + 9 * (lvl - 1))) & 0x1ff;
    let leaf = match page.size {
        PageSize::Large => 2,
        PageSize::Small => 1,
    };
    // Von der Wurzel (Ebene = levels) bis über die Blattebene hinabsteigen, Tabellen bei Bedarf anlegen.
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > leaf {
        let e = tbl + idx(page.addr, lvl) * 8;
        // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
        let mut ent = unsafe { core::ptr::read_volatile(e as *const u64) };
        if ent & 1 != 0 && ent & (1 << 7) != 0 {
            // a 2 MiB page already covers this 4 KiB page
            return Some(());
        }
        if ent & 1 == 0 {
            let next = zero_page()?;
            ent = next | 0b11; // Lesen+Schreiben, zeigt auf nächste Tabelle
                               // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
            unsafe { core::ptr::write_volatile(e as *mut u64, ent) };
        }
        tbl = ent & 0x000f_ffff_ffff_f000;
        lvl -= 1;
    }
    // Blatt: Ebene 2 mit PS (Bit 7) für 2 MiB, Ebene 1 für 4 KiB; Lesen+Schreiben, 1:1
    let ps = if leaf == 2 { 1 << 7 } else { 0 };
    let e = tbl + idx(page.addr, leaf) * 8;
    // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
    unsafe { core::ptr::write_volatile(e as *mut u64, page.addr | ps | 0b11) };
    Some(())
}

/// Builds one second-level table that maps exactly `ranges` 1:1, read and write: inclusive byte
/// ranges already passed through [`ultar_iommu::normalize`] (whole 4 KiB pages, sorted, apart,
/// below the table's limit). 2 MiB pages only for 2 MiB blocks wholly inside a range, 4 KiB pages
/// at unaligned edges ([`ultar_iommu::Pages`]): holes, MMIO and memory the firmware marks unusable
/// stay unmapped even where they share a 2 MiB block with RAM – a device that reaches for them
/// faults. `levels` = depth of the table (3 at 39 bits, 4 at 48 bits). Returns the root (phys).
fn build_slpt(ranges: &[(u64, u64)], levels: u32) -> Option<u64> {
    let root = zero_page()?;
    for &(first, last) in ranges {
        for page in ultar_iommu::Pages::new(first, last) {
            map(root, levels, page)?;
        }
    }
    Some(root)
}

/// Whether the table at `root` translates the device address `gpa` (walks it like the unit does).
fn translates(root: u64, levels: u32, gpa: u64) -> bool {
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let e = tbl + ((gpa >> (12 + 9 * (lvl - 1))) & 0x1ff) * 8;
        // SAFETY: the table pages come from `zero_page` (identity-mapped kernel pages); the index stays inside the 4 KiB page.
        let ent = unsafe { core::ptr::read_volatile(e as *const u64) };
        if ent & 0b11 == 0 {
            return false;
        }
        if lvl == 1 || (lvl == 2 && ent & (1 << 7) != 0) {
            return true;
        }
        tbl = ent & 0x000f_ffff_ffff_f000;
        lvl -= 1;
    }
}

/// Self-check of a built table against its ranges: the first and last byte of every range are
/// translated, the byte before and after it are not. The number of edges checked, or the first
/// address that is wrong.
fn check_edges(root: u64, levels: u32, ranges: &[(u64, u64)]) -> Result<usize, u64> {
    let limit = 1u64 << (12 + 9 * levels);
    let mut n = 0;
    for &(first, last) in ranges {
        for (a, want) in [
            (Some(first), true),
            (Some(last), true),
            (first.checked_sub(1), false),
            (last.checked_add(1).filter(|&a| a < limit), false),
        ] {
            if let Some(a) = a {
                if translates(root, levels, a) != want {
                    return Err(a);
                }
                n += 1;
            }
        }
    }
    Ok(n)
}

/// The working memory of the firmware map as inclusive `(first, last)` byte ranges: the kinds
/// [`crate::mem::top`] counts (loader, boot services, conventional, runtime services, ACPI), i.e.
/// every page a driver's DMA buffer can lie in – not reserved memory, not the unusable kind, not
/// MMIO, not the holes between them.
fn ram_regions(boot: &crate::efi::Boot) -> alloc::vec::Vec<(u64, u64)> {
    boot.regions()
        .filter(|d| matches!(d.typ, 1..=7 | 9 | 10) && d.pages != 0)
        .map(|d| (d.phys, d.phys + d.pages * crate::mem::PAGE - 1))
        .collect()
}

/// Baut Wurzel- und Kontexttabellen. Jedes Gerät in `domains` zeigt mit seiner eigenen Domain-ID auf
/// seine eigene zweite Ebene; **jede andere** Bus/Gerät/Funktion (Hotplug, DMA-Aliasse, leere
/// Steckplätze) auf die gemeinsame zweite Ebene `shared` (Domäne [`ultar_iommu::SHARED_DOMAIN`]).
/// Busse ohne eigenes Gerät teilen eine Kontexttabelle. `aw` = Adressbreiten-Feld (001=39, 010=48 Bit).
fn build_root(shared: u64, aw: u64, domains: &[Domain]) -> Option<u64> {
    let fill = |ctx: u64| {
        let (lo, hi) = ultar_iommu::context_entry(shared, ultar_iommu::SHARED_DOMAIN, aw as u8);
        for d in 0..256u64 {
            // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
            unsafe {
                core::ptr::write_volatile((ctx + d * 16) as *mut u64, lo);
                core::ptr::write_volatile((ctx + d * 16 + 8) as *mut u64, hi);
            }
        }
    };
    let common = zero_page()?;
    fill(common);
    let root = zero_page()?;
    for b in 0..256u64 {
        let mine = domains.iter().filter(|d| d.bus as u64 == b);
        let ctx = if mine.clone().next().is_some() {
            let ctx = zero_page()?;
            fill(ctx);
            for d in mine {
                let (lo, hi) = ultar_iommu::context_entry(d.slpt, d.did, aw as u8);
                let i = (d.dev as u64 & 0x1f) << 3 | (d.func as u64 & 7);
                // SAFETY: as above; i < 256.
                unsafe {
                    core::ptr::write_volatile((ctx + i * 16) as *mut u64, lo);
                    core::ptr::write_volatile((ctx + i * 16 + 8) as *mut u64, hi);
                }
            }
            ctx
        } else {
            common
        };
        // Wurzeleintrag je Bus: present | Zeiger auf die Kontexttabelle
        // SAFETY: as above.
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
    let Some(t) = (unsafe { crate::acpi::find_table(rsdp, b"DMAR") }) else {
        return;
    };
    let (bases, _, _) = units(t);
    for &base in &bases {
        match pmr_off(base) {
            Ok(true) => {
                crate::kprintln!("[iommu] unit {base:#x}: firmware protected memory ranges off")
            }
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

/// Address width from SAGAW (CAP bit 9 = 39 bits/3 levels, bit 10 = 48 bits/4 levels): (levels, the
/// AW field of the context entries); `None` (with a line) when the unit supports neither.
fn address_width(first_cap: u64) -> Option<(u32, u64)> {
    let sagaw = (first_cap >> 8) & 0x1f;
    if sagaw & (1 << 1) != 0 {
        Some((3, 0b001))
    } else if sagaw & (1 << 2) != 0 {
        Some((4, 0b010))
    } else {
        crate::kprintln!(
            "[iommu] no supported address width (SAGAW {sagaw:#x}) - DMA drivers stay locked"
        );
        None
    }
}

/// Switches every unit on (in DMAR order, marking it in [`UNITS`]); returns how many translate.
fn enable_units(bases: &[u64]) -> usize {
    let mut ok = 0;
    for (i, &base) in bases.iter().enumerate() {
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
    ok
}

/// One boot line per unit: registers, segment, scopes and whether it is on.
fn print_units() {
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

/// DMAR lesen, zweite Ebenen (eine gemeinsame, eine je Gerät aus `devs`, dem PCI-Scan) und
/// Wurzeltabelle bauen, alle Einheiten einschalten. Nach `pci::scan`, vor `bind_all` (bevor Treiber
/// mit DMA beginnen). The firmware map (`boot`) says which memory
/// the devices may reach. The outcome is kept as [`State`]: the driver binding asks
/// [`dma_blocked`] for every device, so a device whose unit did not switch on gets no driver.
pub fn init(rsdp: u64, boot: &crate::efi::Boot, devs: &[crate::pci::PciDev]) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::acpi::find_table(rsdp, b"DMAR") }) else {
        crate::kprintln!(
            "[iommu] no DMAR - no DMA protection (no VT-d): every device reaches all memory"
        );
        STATE.store(State::NoVtd as u8, Ordering::Relaxed);
        return;
    };
    let (bases, first_cap, did_count) = units(t);
    let n = bases.len();
    if n == 0 {
        crate::kprintln!("[iommu] DMAR without a unit - no VT-d: every device reaches all memory");
        STATE.store(State::NoVtd as u8, Ordering::Relaxed);
        return;
    }
    // from here on VT-d exists: whatever fails below leaves the drivers locked (fail-closed)
    STATE.store(State::Failed as u8, Ordering::Relaxed);
    let Some((levels, aw)) = address_width(first_cap) else {
        return;
    };
    let reserved = reserved_regions(t);
    for (first, last) in &reserved {
        crate::kprintln!("[iommu] reserved region {first:#x}..={last:#x} stays reachable (RMRR)");
    }
    let ram = ram_regions(boot);
    let ram_n = ram.len();
    // RAM and RMRR together, whole 4 KiB pages, sorted, merged, cut at the table's limit
    let mut ranges: alloc::vec::Vec<(u64, u64)> =
        ram.iter().chain(reserved.iter()).copied().collect();
    let kept = ultar_iommu::normalize(&mut ranges, 1u64 << (12 + 9 * levels));
    ranges.truncate(kept);
    let Some(shared) = build_slpt(&ranges, levels) else {
        crate::kprintln!("[iommu] no memory for page tables - DMA drivers stay locked");
        return;
    };
    // a domain of its own for every device of the scan: own domain id, own second-level table.
    // Stage 1 fills each with the same mapping as the shared one (only its own buffers: OFFEN-PLAN 7.12).
    let mut domains = alloc::vec::Vec::new();
    for (i, d) in devs.iter().enumerate() {
        let Some(did) = ultar_iommu::device_domain(i, did_count) else {
            crate::kprintln!(
                "[iommu] {}: no domain id left (units offer {did_count}) - shared domain",
                d.id()
            );
            continue;
        };
        let Some(slpt) = build_slpt(&ranges, levels) else {
            crate::kprintln!("[iommu] no memory for page tables - DMA drivers stay locked");
            return;
        };
        domains.push(Domain {
            bus: d.bus,
            dev: d.dev,
            func: d.func,
            did,
            slpt,
        });
    }
    // the tables must end exactly at the ranges' edges, otherwise nothing is switched on
    let mut edges = 0;
    for slpt in core::iter::once(shared).chain(domains.iter().map(|d| d.slpt)) {
        match check_edges(slpt, levels, &ranges) {
            Ok(e) => edges += e,
            Err(a) => {
                crate::kprintln!("[iommu] table check failed at {a:#x} - DMA drivers stay locked");
                return;
            }
        }
    }
    let Some(root) = build_root(shared, aw, &domains) else {
        crate::kprintln!("[iommu] no memory for the root table - DMA drivers stay locked");
        return;
    };
    let own = domains.len();
    *DOMAINS.lock() = domains;
    ROOT.store(root, Ordering::Relaxed);
    if n > MAX_UNITS {
        crate::kprintln!("[iommu] DMAR names {n} units, the kernel switches on {MAX_UNITS} - the others stay off, their devices locked");
    }
    let ok = enable_units(&bases[..n.min(MAX_UNITS)]);
    // protection counts as on only when every unit the DMAR names translates
    let state = match ultar_iommu::outcome(n, ok) {
        ultar_iommu::Outcome::Complete => State::Complete,
        ultar_iommu::Outcome::Partial => State::Partial,
        ultar_iommu::Outcome::Failed => State::Failed,
    };
    ON.store(state == State::Complete, Ordering::Relaxed);
    STATE.store(state as u8, Ordering::Relaxed);
    BASE0.store(bases[0], Ordering::Relaxed);
    print_units();
    {
        let mut line = alloc::string::String::new();
        for d in DOMAINS.lock().iter() {
            line.push_str(&alloc::format!(
                " {:02x}:{:02x}.{}={}",
                d.bus,
                d.dev,
                d.func,
                d.did
            ));
        }
        crate::kprintln!(
            "[iommu] {own} device domain(s), the rest in domain {}:{line}",
            ultar_iommu::SHARED_DOMAIN
        );
        let mut r = alloc::string::String::new();
        for (first, last) in ranges.iter().take(8) {
            r.push_str(&alloc::format!(" {first:#x}..={last:#x}"));
        }
        crate::kprintln!(
            "[iommu] table check: {edges} range edges exact (4 KiB pages at unaligned edges):{r}"
        );
    }
    let ver = rd32(bases[0], VER);
    crate::kprintln!(
        "[iommu] VT-d {}.{}: {ok}/{n} unit(s) on, DMA protection for {} RAM region(s) ({} range(s) with RMRR) up to {} MiB ({}-level table){}",
        (ver >> 4) & 0xf,
        ver & 0xf,
        ram_n,
        kept,
        crate::mem::top(boot) >> 20,
        levels,
        if state == State::Complete { "" } else { " - INCOMPLETE, devices of the units that are off get no driver" }
    );
}

/// The domain id of the device `bus:dev.func`: its own when [`init`] gave it one, otherwise the
/// shared one; `None` while no table is in force.
pub fn domain_of(bus: u8, dev: u8, func: u8) -> Option<u16> {
    if ROOT.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let own = DOMAINS
        .lock()
        .iter()
        .find(|d| (d.bus, d.dev, d.func) == (bus, dev, func))
        .map(|d| d.did);
    Some(own.unwrap_or(ultar_iommu::SHARED_DOMAIN))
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
        let (b, d, f) = ((sid >> 8) as u8, ((sid >> 3) & 0x1f) as u8, (sid & 7) as u8);
        crate::kprintln!(
            "[iommu] fault {i}: device {:02x}:{:02x}.{} (domain {}) address {:#x} reason {:#x} {}",
            b,
            d,
            f,
            domain_of(b, d, f).unwrap_or(0),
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
