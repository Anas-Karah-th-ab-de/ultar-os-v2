//! IOMMU (Intel VT-d, AMD-Vi in [`amd`]): DMA-Umleitung. Ohne sie darf jedes Gerät per Bus-Master in jeden physischen
//! Speicher schreiben – der klassische Angriff eines bösartigen oder fehlerhaften Geräts (auch über
//! Modem-/Chip-Firmware). Mit VT-d übersetzt eine Hardware-Einheit jede Geräte-Adresse über
//! Seitentabellen; was dort nicht abgebildet ist, löst einen Fehler aus statt eines Zugriffs.
//!
//! Stufe 1: nur der Arbeitsspeicher der Firmware-Karte (plus RMRR) ist überhaupt abbildbar – mit
//! 2-MiB-Seiten nur dort, wo der ganze 2-MiB-Block in einem Bereich liegt, an unausgerichteten
//! Rändern mit 4-KiB-Seiten (Rechnung: `ultar-iommu`, host-getestet); kein Gerät erreicht
//! Firmware, SMRAM, MMIO-Register anderer Geräte oder Speicherlöcher.
//!
//! Stufe 2 (OFFEN-PLAN 7.12): jedes Gerät des PCI-Scans hat eine **eigene Domäne** (eigene
//! Domain-ID, eigene Seitentabelle), die **nur seine DMA-Puffer** abbildet (`dma::dma_alloc`
//! trägt ein, `dma::dma_free` trägt aus und leert die IOTLB, dann erst wird der Speicher frei)
//! und die RMRR-Bereiche, die die Firmware für dieses Gerät nennt. Alle übrigen Requester-IDs
//! teilen die Domäne 1 mit nur den RMRR-Bereichen. Kein Gerät bekommt pauschal den RAM: die
//! Übergangsliste mit einer Tabelle für den ganzen RAM gibt es seit 06.12.2026 nicht mehr
//! (docs/archiv/integration/iommu.md).
//!
//! Fail-closed: hat die Maschine VT-d, bekommt ein Gerät nur dann einen Treiber, wenn die Einheit,
//! die es übersetzt (DRHD-Geräte-Scopes bzw. INCLUDE_PCI_ALL), eingeschaltet ist ([`dma_blocked`]).
//! "Schutz an" ([`active`]) gilt nur, wenn jede Einheit übersetzt.
//!
//! Die Unterbrechungen leitet [`ir`] um; ein im Betrieb angestecktes Gerät bekommt seine Domäne in [`neu`].

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

mod amd;
mod dma;
mod dmar;
mod domains;
mod fault;
pub mod ir;
mod kontext;
mod neu;
mod qi;
mod stopp;
mod tables;
pub use dma::{attach, check_limit, check_quarantine, check_stop, dma_alloc, dma_free, dma_map, dma_unmap, each_buffer, hide_buffers, isolates, text, DmaDev};
pub use kontext::{check_domain, point_elsewhere, ready, returned};
pub use neu::add_device;
pub use stopp::{keep, lift_after_reset, stop_device, stopped};
pub use ultar_iommu::stop::Why;
use dmar::{owner, units};
use domains::{build, print_domains, Built};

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
/// Phys. Adresse der gemeinsamen Wurzeltabelle (einmal gebaut, von allen Einheiten genutzt); bei
/// AMD-Vi die Gerätetabelle. Nicht 0: eine Tabelle ist in Kraft.
static ROOT: AtomicU64 = AtomicU64::new(0);
/// The outcome of `init` as [`State`] (see there); read by the driver binding and `sicherheit`.
static STATE: AtomicU8 = AtomicU8::new(State::NoVtd as u8);
/// The owner's choice for machines without VT-d (`\ultar\dma-schutz`, [`ultar_iommu::policy`]).
static CHOICE: AtomicU8 = AtomicU8::new(0);
/// The firmware has an IVRS (AMD IOMMU) but names no unit the kernel can drive: it counts as a
/// machine without an IOMMU, and says so. With units the kernel drives AMD-Vi ([`amd`]).
static AMD_VI: AtomicBool = AtomicBool::new(false);

/// Firmware phase, before any driver: the owner's choice for a machine without VT-d. A missing or
/// unreadable file leaves the default (locked on real hardware).
///
/// # Safety
/// Only in the firmware phase, with the `image`/`st` the firmware passed.
// SAFETY: (for the checker) the caller guarantees the firmware phase.
pub unsafe fn firmware_phase(image: crate::efi::Handle, st: *mut crate::efi::SystemTable) {
    let mut buf = [0u8; 32];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    if let Some(n) = unsafe { crate::efi::datei_lesen(image, st, ultar_iommu::policy::FILE, &mut buf) } {
        CHOICE.store(ultar_iommu::policy::Choice::parse(&buf[..n.min(buf.len())]).as_u8(), Ordering::Relaxed);
    }
}

fn choice() -> ultar_iommu::policy::Choice {
    ultar_iommu::policy::Choice::from_u8(CHOICE.load(Ordering::Relaxed))
}

/// What the kernel knows about DMA protection after [`init`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum State {
    /// The machine reports no VT-d (no DMAR, no unit): nothing to switch on. On real hardware
    /// **fail-closed**: no PCI driver binds unless the owner allowed it in `\ultar\dma-schutz`;
    /// inside a virtual machine drivers bind (the hypervisor sees all memory anyway), see
    /// [`ultar_iommu::policy`].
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
    /// A bridge and everything behind it (type 2). The buses it forwards are read when they are asked for: a hot-plug
    /// slot gets its buses later.
    Bridge { bus: u8, dev: u8, func: u8 },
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

/// A device with a domain of its own: requester id, domain id, root of its second-level table,
/// where its context entry lies, what the table maps and which driver has the device.
struct Domain {
    bus: u8,
    dev: u8,
    func: u8,
    did: u16,
    slpt: u64,
    /// Physical address of the device's context entry (set by `build_root`) and the words the kernel wrote there.
    ctx: u64,
    want: [u64; 4],
    /// The pages of `slpt` with their users: the RMRR of the device and its DMA buffers.
    space: ultar_iommu::space::Space,
    /// Driver bound last (`attach`).
    driver: Option<&'static str>,
}

/// The per-device domains [`init`] built, in scan order.
static DOMAINS: spin::Mutex<alloc::vec::Vec<Domain>> = spin::Mutex::new(alloc::vec::Vec::new());
/// The shared domain 1 (requester ids without a device of their own): its table and bookkeeping.
/// It maps the RMRR regions only.
static SHARED: spin::Mutex<(u64, ultar_iommu::space::Space)> =
    spin::Mutex::new((0, ultar_iommu::space::Space::new()));
/// Depth of every second-level table (3 or 4).
static LEVELS: AtomicU32 = AtomicU32::new(4);
/// A unit without coherent page walks (ECAP.C = 0) is on: table writes go back to memory.
static FLUSH: AtomicBool = AtomicBool::new(false);
/// A unit with caching mode (CAP.CM) is on: entering a page needs an IOTLB invalidation too.
static CACHING: AtomicBool = AtomicBool::new(false);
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

/// Writes GCMD with `set` on and `clear` off, keeping the persistent bits that are on now
/// (translation, queued invalidation, interrupt remapping): see [`ultar_iommu::gcmd`].
fn gcmd(base: u64, set: u32, clear: u32) {
    wr32(base, GCMD, ultar_iommu::gcmd::value(rd32(base, GSTS), set, clear));
}

/// Writes the cache lines of `[addr, addr + len)` back where a unit does not snoop (ECAP.C = 0 on
/// some unit): tables and queues the units read from memory.
fn flush_range(addr: u64, len: u64) {
    if !FLUSH.load(Ordering::Relaxed) {
        return;
    }
    let mut a = addr & !63;
    while a < addr + len {
        // SAFETY: writes the cache line of a mapped kernel page back; no other effect.
        unsafe { core::arch::asm!("clflush [{0}]", in(reg) a) };
        a += 64;
    }
    // SAFETY: orders the write-backs before what follows; no other effect.
    unsafe { core::arch::asm!("mfence") };
}

fn zero_page() -> Option<u64> {
    let p = crate::mem::alloc_page_kernel()?;
    // SAFETY: frisch zugeteilte, identisch abgebildete Seite; auf null setzen vor Gebrauch.
    unsafe { core::ptr::write_bytes(p as *mut u8, 0, 4096) };
    Some(p)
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

/// Kontext-Zwischenspeicher und IOTLB einer Einheit global leeren; eine Einheit, die das nicht
/// bestätigt (Zeitüberschreitung, Granularität 00, Fehler der Warteschlange), bleibt aus – fail-closed
/// wie bei PMEN. Über die Warteschlange, wenn die Einheit sie anbietet (ab Version 6 der einzige Weg).
fn invalidate_all(base: u64) -> Result<(), &'static str> {
    let cap = rd64(base, CAP);
    if qi::enable(base)? {
        let batch = [
            ultar_iommu::qi::context_global(),
            ultar_iommu::qi::iotlb_global(cap & (1 << 55) != 0, cap & (1 << 54) != 0),
        ];
        qi::submit(base, &batch)
            .unwrap_or(Err(ultar_iommu::inval::Unconfirmed::Ignored))
            .map_err(|_| "global invalidation through the queue not confirmed")?;
    } else if !ultar_iommu::qi::has_register_invalidation(rd32(base, VER)) {
        return Err("no queued invalidation (ECAP.QI) and no register invalidation (VT-d version 6 or later)");
    } else {
        use ultar_iommu::inval;
        let poll = |off: u64, status: fn(u64) -> Option<Result<(), inval::Unconfirmed>>| {
            inval::wait(100_000, || rd64(base, off), status, crate::arch::pause)
        };
        wr64(base, CCMD, inval::context_global());
        poll(CCMD, inval::context_status).map_err(|_| "global context-cache invalidation not confirmed")?;
        let iro = ((rd64(base, ECAP) >> 8) & 0x3ff) * 16;
        wr64(base, iro + 8, inval::iotlb_global());
        poll(iro + 8, inval::iotlb_status).map_err(|_| "global IOTLB invalidation not confirmed")?;
    }
    Ok(())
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
        gcmd(base, 1 << 27, 0);
        let mut flushed = false;
        for _ in 0..100_000 {
            if rd32(base, GSTS) & (1 << 27) == 0 {
                flushed = true;
                break;
            }
            crate::arch::pause();
        }
        if !flushed {
            return Err("write buffer flush not confirmed");
        }
    }
    // Wurzeltabelle (Legacy-Format, nicht erweitert)
    wr64(base, RTADDR, root);
    gcmd(base, SRTP, 0);
    if !warte(base, RTPS) {
        return Err("root table not taken over");
    }
    invalidate_all(base)?;
    // Übersetzung einschalten
    gcmd(base, TE, 0);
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
            "[iommu] unit {:#x}: cap {:#x} ecap {:#x} segment {} scopes {}{}{}{}",
            u.base,
            rd64(u.base, CAP),
            rd64(u.base, ECAP),
            u.segment,
            u.scopes.len(),
            if u.include_all { " +all" } else { "" },
            if qi::on(u.base) { " queued-invalidation" } else { "" },
            if u.on { "" } else { " OFF" }
        );
    }
}

/// Switches the units on (at most [`MAX_UNITS`]) and keeps the outcome: protection counts as on
/// only when every unit the DMAR names translates. How many translate, and the state.
fn switch_on(bases: &[u64]) -> (usize, State) {
    let n = bases.len();
    if n > MAX_UNITS {
        crate::kprintln!("[iommu] DMAR names {n} units, the kernel switches on {MAX_UNITS} - the others stay off, their devices locked");
    }
    let ok = enable_units(&bases[..n.min(MAX_UNITS)]);
    let state = match ultar_iommu::outcome(n, ok) {
        ultar_iommu::Outcome::Complete => State::Complete,
        ultar_iommu::Outcome::Partial => State::Partial,
        ultar_iommu::Outcome::Failed => State::Failed,
    };
    ON.store(state == State::Complete, Ordering::Relaxed);
    STATE.store(state as u8, Ordering::Relaxed);
    if let Some(&first) = bases.first() {
        BASE0.store(first, Ordering::Relaxed);
    }
    (ok, state)
}

/// DMAR lesen, zweite Ebenen (gemeinsame Domäne 1 mit den RMRR, eine je Gerät aus `devs`, dem
/// PCI-Scan, mit seinen RMRR) und Wurzeltabelle bauen, alle Einheiten einschalten. Nach `pci::scan`, vor `bind_all` (bevor Treiber
/// mit DMA beginnen). The firmware map (`boot`) says which memory
/// the devices may reach. The outcome is kept as [`State`]: the driver binding asks
/// [`dma_blocked`] for every device, so a device whose unit did not switch on gets no driver.
pub fn init(rsdp: u64, boot: &crate::efi::Boot, devs: &[crate::pci::PciDev]) {
    // SAFETY: find_table liest nur die von der Firmware übergebenen ACPI-Tabellen.
    let Some(t) = (unsafe { crate::acpi::find_table(rsdp, b"DMAR") }) else {
        // SAFETY: as above (only the firmware's ACPI tables are read).
        if let Some(ivrs) = unsafe { crate::acpi::find_table(rsdp, b"IVRS") } {
            amd::init(ivrs, boot, devs);
            if state() != State::NoVtd {
                return;
            }
            AMD_VI.store(true, Ordering::Relaxed);
        }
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
    let Some(Built { root, edges, own, ranges, ram_n }) = build(t, boot, devs, did_count, (levels, aw)) else {
        return;
    };
    let kept = ranges.len();
    for &b in &bases {
        if rd64(b, ECAP) & 1 == 0 {
            FLUSH.store(true, Ordering::Relaxed);
        }
        if rd64(b, CAP) & (1 << 7) != 0 {
            CACHING.store(true, Ordering::Relaxed);
        }
    }
    ROOT.store(root, Ordering::Relaxed);
    let (ok, state) = switch_on(&bases);
    let on: alloc::vec::Vec<u64> = UNITS.lock().iter().filter(|u| u.on).map(|u| u.base).collect();
    fault::arm(&on);
    ir::enable(&on);
    print_units();
    print_domains(own, edges, &ranges);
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
/// machine has VT-d, or would reach all memory on real hardware without VT-d), or `None` when it
/// may bind. Fail-closed: with VT-d present, a device binds only when the unit that translates it
/// is on. Without VT-d, [`ultar_iommu::policy::without_iommu`] decides (locked on real hardware
/// unless the owner allowed it; bound in a virtual machine). Off for a remote test: nothing locked.
pub fn dma_blocked(bus: u8, dev: u8, func: u8) -> Option<&'static str> {
    match state() {
        State::Off => None,
        State::NoVtd => ultar_iommu::policy::without_iommu(choice(), crate::cpuschutz::faehigkeiten().hypervisor),
        State::Failed => Some("DMA protection could not be set up although the machine has VT-d (locked, fail-closed)"),
        State::Partial | State::Complete if amd::on() => amd::blocked(bus, dev, func),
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

/// A device [`dma_blocked`] locked may still master the bus because the firmware switched it on
/// (it read the start disk, the USB keyboard): bus mastering off, so the lock also holds where no
/// unit translates (no VT-d, or a unit that stayed off). Two classes keep it: host bridges, which
/// issue no DMA of their own, and display controllers, whose firmware scanout shows the start
/// picture (the framebuffer the firmware set up, read by the display engine).
pub fn quiet_locked(d: &crate::pci::PciDev) {
    if d.class == 0x03 || (d.class == 0x06 && d.subclass == 0x00) {
        return;
    }
    let cmd = d.r32(0x04) & 0xffff;
    if cmd & (1 << 2) == 0 {
        return;
    }
    // the upper half is the status register (write 1 to clear): write zeroes there
    d.w32(0x04, cmd & !(1 << 2));
    let now = d.r32(0x04) & 0xffff;
    crate::kprintln!("[iommu] {}: locked, bus mastering the firmware left on is off (command {cmd:#x} -> {now:#x})", d.id());
}

/// One line for `sicherheit`: how far the DMA protection reaches.
pub fn state_text() -> &'static str {
    match state() {
        State::NoVtd => match ultar_iommu::policy::without_iommu(choice(), crate::cpuschutz::faehigkeiten().hypervisor) {
            Some(_) if AMD_VI.load(Ordering::Relaxed) => "keine (ivrs ohne einheit) - dma-geraete gesperrt",
            Some(_) => "keine (kein vt-d) - dma-geraete gesperrt",
            None if AMD_VI.load(Ordering::Relaxed) => "keine (ivrs ohne einheit) - treiber erlaubt, geraete ungeschuetzt",
            None if crate::cpuschutz::faehigkeiten().hypervisor => "keine (virtuelle maschine ohne vt-d) - treiber erlaubt",
            None => "keine (kein vt-d) - vom inhaber erlaubt, geraete ungeschuetzt",
        },
        State::Off => "aus (ferntest noiommu)",
        State::Failed => "fehlgeschlagen - dma-geraete gesperrt",
        State::Partial => "teilweise - geraete abgeschalteter einheiten gesperrt",
        State::Complete if amd::on() => "an (amd-vi)",
        State::Complete => "an",
    }
}

/// After the drivers started (and after `iommu probe`): the DMA faults the units recorded (source
/// device, address, reason) go to the log, so a device that fails behind the IOMMU says why. The
/// fault event ([`fault`]) does the same as soon as a fault happens.
pub fn report() {
    if amd::on() {
        return amd::report();
    }
    let base = BASE0.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    crate::kprintln!("[iommu] fault status {:#x}", rd32(base, FSTS));
    fault::poll();
}

/// DMA faults the units reported since the start (every device).
pub fn faults() -> u64 {
    fault::total()
}

/// Kern 0 has nothing to do: the faults the fault event took are evaluated (cheap when none).
pub fn idle() {
    fault::work();
    kontext::watch();
}

/// Ob der DMA-Schutz vollständig aktiv ist – jede Einheit übersetzt (für Protokoll/Selbsttest).
pub fn active() -> bool {
    ON.load(Ordering::Relaxed)
}
