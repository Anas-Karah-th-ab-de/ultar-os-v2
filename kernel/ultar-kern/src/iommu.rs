//! IOMMU (Intel VT-d): DMA-Umleitung. Ohne sie darf jedes Gerät per Bus-Master in jeden physischen
//! Speicher schreiben – der klassische Angriff eines bösartigen oder fehlerhaften Geräts (auch über
//! Modem-/Chip-Firmware). Mit VT-d übersetzt eine Hardware-Einheit jede Geräte-Adresse über
//! Seitentabellen; was dort nicht abgebildet ist, löst einen Fehler aus statt eines Zugriffs.
//!
//! Stufe 1 (hier): eine gemeinsame zweite Übersetzungsebene bildet **nur den nutzbaren Arbeits-
//! speicher** 1:1 ab und sonst nichts. Damit laufen alle Treiber unverändert weiter (ihre DMA-Puffer
//! liegen im RAM), aber kein Gerät erreicht mehr Firmware, SMRAM, MMIO-Register anderer Geräte oder
//! Speicherlöcher. Jedes Gerät bekommt denselben Bereich (Standard-Domäne). Eine eigene Domäne je
//! Gerät mit nur seinen Puffern ist der nächste Schritt (docs/integration/iommu.md).
//!
//! Unterbrechungs-Umleitung bleibt aus: die MSI (`msi`) behalten das einfache Format. Nur die
//! DMA-Umleitung wird eingeschaltet.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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

/// Baut die gemeinsame zweite Übersetzungsebene: `[0, ram_top)` mit 2-MiB-Seiten, Lesen+Schreiben,
/// and the reserved regions the firmware names for its devices (`reserved`, see [`reserved_regions`]).
/// `levels` = Tiefe der Tabelle (3 bei 39-Bit, 4 bei 48-Bit). Gibt die Wurzel (phys) zurück.
fn build_slpt(ram_top: u64, levels: u32, reserved: &[(u64, u64)]) -> Option<u64> {
    let root = zero_page()?;
    let limit = 1u64 << (12 + 9 * levels);
    let ram = (0, ram_top.saturating_sub(1));
    for &(first, last) in core::iter::once(&ram).chain(reserved) {
        let mut gpa = first & !(MIB2 - 1);
        while gpa <= last && gpa < limit {
            map_2m(root, levels, gpa)?;
            gpa += MIB2;
        }
    }
    Some(root)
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
fn pmr_off(base: u64) -> bool {
    let cap = rd64(base, CAP);
    if cap & (0b11 << 5) == 0 || rd32(base, PMEN) & (1 << 31) == 0 {
        return false;
    }
    wr32(base, PMEN, 0);
    for _ in 0..100_000 {
        if rd32(base, PMEN) & 1 == 0 {
            break;
        }
        crate::arch::pause();
    }
    true
}

/// The firmware's protected memory ranges off on every unit (also when the IOMMU stays off).
pub fn protection_ranges_off(rsdp: u64) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::apic::find_table(rsdp, b"DMAR") }) else { return };
    let (bases, n, _) = units(t);
    for &base in &bases[..n] {
        if pmr_off(base) {
            crate::kprintln!("[iommu] unit {base:#x}: firmware protected memory ranges off");
        }
    }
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
    if pmr_off(base) {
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
/// capability register of the first one.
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
    while off + 4 <= len && n < bases.len() {
        // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
        let typ = unsafe { core::ptr::read_unaligned((t + off) as *const u16) };
        let slen = unsafe { core::ptr::read_unaligned((t + off + 2) as *const u16) } as u64;
        if slen == 0 {
            break;
        }
        if typ == 0 {
            // DRHD: Flags u8 (off+4), reserviert u8, Segment u16, Registerbasis u64 (off+8)
            // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
            let base = unsafe { core::ptr::read_unaligned((t + off + 8) as *const u64) };
            if base != 0 {
                crate::paging::map_identity(base & !0xfff, (base & !0xfff) + 0x1000, true);
                if first_cap == 0 {
                    first_cap = rd64(base, CAP);
                }
                bases[n] = base;
                n += 1;
            }
        }
        off += slen;
    }
    (bases, n, first_cap)
}

/// DMAR lesen, zweite Ebene und Wurzeltabelle bauen, alle Einheiten einschalten. Nach `pci::scan`,
/// vor `bind_all` (bevor Treiber mit DMA beginnen). `ram_top` = oberste Adresse des nutzbaren RAM.
pub fn init(rsdp: u64, ram_top: u64) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::apic::find_table(rsdp, b"DMAR") }) else {
        crate::kprintln!("[iommu] no DMAR - no DMA protection (no VT-d)");
        return;
    };
    let (bases, n, first_cap) = units(t);
    if n == 0 {
        crate::kprintln!("[iommu] DMAR without a unit - no VT-d");
        return;
    }
    // Adressbreite aus SAGAW (CAP Bit 9 = 39 Bit/3 Ebenen, Bit 10 = 48 Bit/4 Ebenen) wählen
    let sagaw = (first_cap >> 8) & 0x1f;
    let (levels, aw) = if sagaw & (1 << 1) != 0 {
        (3u32, 0b001u64)
    } else if sagaw & (1 << 2) != 0 {
        (4u32, 0b010u64)
    } else {
        crate::kprintln!("[iommu] no supported address width (SAGAW {sagaw:#x}) - no VT-d");
        return;
    };
    let (reserved, reserved_n) = reserved_regions(t);
    for (first, last) in &reserved[..reserved_n] {
        crate::kprintln!("[iommu] reserved region {first:#x}..={last:#x} stays reachable (RMRR)");
    }
    let Some(slpt) = build_slpt(ram_top, levels, &reserved[..reserved_n]) else {
        crate::kprintln!("[iommu] no memory for page tables - no VT-d");
        return;
    };
    let Some(root) = build_root(slpt, aw) else {
        crate::kprintln!("[iommu] no memory for the root table - no VT-d");
        return;
    };
    ROOT.store(root, Ordering::Relaxed);
    let mut ok = 0;
    for &base in &bases[..n] {
        match enable_unit(base) {
            Ok(()) => ok += 1,
            Err(e) => crate::kprintln!("[iommu] unit {base:#x}: {e}"),
        }
    }
    ON.store(ok > 0, Ordering::Relaxed);
    BASE0.store(bases[0], Ordering::Relaxed);
    for &base in &bases[..n] {
        crate::kprintln!("[iommu] unit {base:#x}: cap {:#x} ecap {:#x}", rd64(base, CAP), rd64(base, ECAP));
    }
    let ver = rd32(bases[0], VER);
    crate::kprintln!(
        "[iommu] VT-d {}.{}: {ok}/{n} unit(s) on, DMA protection for RAM up to {} MiB ({}-level table)",
        (ver >> 4) & 0xf,
        ver & 0xf,
        ram_top >> 20,
        levels
    );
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

/// Ob der DMA-Schutz aktiv ist (für Protokoll/Selbsttest).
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
