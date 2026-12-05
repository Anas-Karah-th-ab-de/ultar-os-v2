//! DMA-Puffer je Gerät (OFFEN-PLAN 7.12): jede Gerätedomäne bildet nur die Puffer ab, die ihr
//! Treiber über [`dma_alloc`] bekommen hat, dazu die RMRR-Bereiche, die die Firmware für dieses
//! Gerät nennt. [`dma_alloc`] trägt die Seiten (Identität, IOVA = phys) in die zweite Ebene der
//! Gerätedomäne ein, [`dma_free`] trägt sie aus, leert die IOTLB der Domäne auf jeder Einheit und
//! gibt erst danach den Speicher frei. Die Buchhaltung (Seiten mit Nutzerzahl) und das Ein-/Austragen
//! in der Tabelle sind `ultar_iommu::space` und `ultar_iommu::table` (host-getestet).
//!
//! Übergang: Treiber in [`UEBERGANG`] teilen DMA-Speicher noch ohne Gerätebezug zu; beim Binden
//! ([`attach`]) zeigt der Kontexteintrag ihres Geräts auf die Tabelle mit dem ganzen RAM. Nur ihre
//! Domänen – alle anderen bleiben bei ihren eigenen Puffern. Sichtbar im Protokoll und in
//! `/proc/ultar/iommu` ([`text`]).

use super::{rd64, state, wr64, State, UNITS};
use super::{CAP, CCMD, DOMAINS, ECAP, FLUSH, FULL, LEVELS, ROOT, SHARED};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::Ordering;
use ultar_iommu::space::{NotMapped, Space};
use ultar_iommu::table;

/// Treiber, die ihre DMA-Puffer noch nicht über [`dma_alloc`] zuteilen (Grund je Eintrag). Ihre
/// Gerätedomäne bildet bis zur Umstellung den ganzen RAM ab (wie vor 7.12). Ziel: leer.
pub const UEBERGANG: &[&str] = &[
    // WLAN: DMA-Speicher über `iwl_trans::dma` ohne Gerätebezug; nur am Gerät prüfbar
    "gen-iwl",
    // GuC-/GT-Puffer, GTT und Bildspeicher (auch fremder Speicher, `dma_map` fehlt); nur am Gerät
    "intel-display",
    // GSP- und Bildspeicher über `nvidia::memory`; nur am Gerät prüfbar
    "nvidia-display",
    // Puffer über `intel_npu::hw`; nur am Gerät prüfbar
    "intel-npu",
    // Ringe des Host-Interface über `usb4::pages`; nur am Gerät prüfbar
    "usb4",
];

/// The device a DMA buffer is for (its requester id on segment 0).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DmaDev {
    bus: u8,
    dev: u8,
    func: u8,
}

impl DmaDev {
    /// The device `d` of the PCI scan.
    pub fn of(d: &crate::pci::PciDev) -> Self {
        DmaDev { bus: d.bus, dev: d.dev, func: d.func }
    }
}

/// One buffer [`dma_alloc`] handed out (only while domains are in force).
struct Alloc {
    addr: u64,
    pages: u64,
    dev: DmaDev,
}

static ALLOCS: spin::Mutex<Vec<Alloc>> = spin::Mutex::new(Vec::new());

/// Whether per-device tables are in force (VT-d on, tables built).
fn managed() -> bool {
    matches!(state(), State::Partial | State::Complete) && ROOT.load(Ordering::Relaxed) != 0
}

fn mem() -> super::tables::Phys {
    super::tables::Phys { flush: FLUSH.load(Ordering::Relaxed) }
}

/// Waits until `bit` of the 64-bit register `off` clears (an invalidation is done).
fn wait_clear(base: u64, off: u64, bit: u64) {
    for _ in 0..1_000_000 {
        if rd64(base, off) & bit == 0 {
            return;
        }
        crate::arch::pause();
    }
    crate::kprintln!("[iommu] unit {base:#x}: invalidation at {off:#x} not confirmed");
}

/// Flushes the unit's write buffer where it needs that (CAP.RWBF) before an invalidation.
fn flush_write_buffer(base: u64) {
    if rd64(base, CAP) & (1 << 4) != 0 {
        super::wr32(base, super::GCMD, 1 << 27);
        for _ in 0..100_000 {
            if super::rd32(base, super::GSTS) & (1 << 27) == 0 {
                break;
            }
            crate::arch::pause();
        }
    }
}

/// Domain-selective IOTLB invalidation (IIRG = 10, DID in bits 47:32) on every unit that is on,
/// draining reads and writes where the unit can (CAP.DRD/DWD): after it no translation of the
/// domain's removed pages is left in a unit.
fn invalidate_iotlb(did: u16) {
    for u in UNITS.lock().iter().filter(|u| u.on) {
        flush_write_buffer(u.base);
        let cap = rd64(u.base, CAP);
        let drain = if cap & (1 << 55) != 0 { 1 << 49 } else { 0 } | if cap & (1 << 54) != 0 { 1 << 48 } else { 0 };
        let iro = ((rd64(u.base, ECAP) >> 8) & 0x3ff) * 16;
        wr64(u.base, iro + 8, 1u64 << 63 | 2u64 << 60 | drain | (did as u64) << 32);
        wait_clear(u.base, iro + 8, 1 << 63);
    }
}

/// Domain-selective context-cache invalidation (CIRG = 10) on every unit that is on, then the
/// IOTLB of the domain (the specification asks for both after a context entry changes).
fn invalidate_context(did: u16) {
    for u in UNITS.lock().iter().filter(|u| u.on) {
        flush_write_buffer(u.base);
        wr64(u.base, CCMD, 1u64 << 63 | 2u64 << 61 | did as u64);
        wait_clear(u.base, CCMD, 1 << 63);
    }
    invalidate_iotlb(did);
}

/// Runs `f` on the domain of `dev` (domain id, table, bookkeeping) with interrupts off and the
/// tables locked; `None` for a domain that maps the whole RAM (transition: nothing to enter). A
/// device without a domain of its own uses the shared one.
fn with_domain<R>(dev: DmaDev, f: impl FnOnce(Option<(u16, u64, &mut Space)>) -> R) -> R {
    crate::apic::without_interrupts(|| {
        let mut doms = DOMAINS.lock();
        if let Some(d) = doms.iter_mut().find(|d| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func)) {
            return if d.full { f(None) } else { f(Some((d.did, d.slpt, &mut d.space))) };
        }
        drop(doms);
        let mut shared = SHARED.lock();
        let (slpt, space) = &mut *shared;
        f(Some((ultar_iommu::SHARED_DOMAIN, *slpt, space)))
    })
}

/// Enters the pages `first..=last` into the domain of `dev`; `false` without table memory (then
/// nothing changed).
fn enter(dev: DmaDev, first: u64, last: u64) -> bool {
    let levels = LEVELS.load(Ordering::Relaxed);
    with_domain(dev, |dom| {
        let Some((did, slpt, space)) = dom else { return true };
        let fresh = space.add(first, last);
        let mut m = mem();
        for (i, &(f, l)) in fresh.iter().enumerate() {
            if table::map_run(&mut m, slpt, levels, f, l).is_none() {
                for &(f2, l2) in &fresh[..i] {
                    table::unmap_run(&mut m, slpt, levels, f2, l2);
                }
                let _ = space.remove(first, last);
                return false;
            }
        }
        // caching mode (CAP.CM, e.g. QEMU): the unit may cache "not present" – invalidate after
        // entering, too
        if !fresh.is_empty() && super::CACHING.load(Ordering::Relaxed) {
            invalidate_iotlb(did);
        }
        true
    })
}

/// Removes the pages `first..=last` from the domain of `dev` and invalidates its IOTLB; `Err`
/// (nothing changed) when they are not all mapped there.
fn leave(dev: DmaDev, first: u64, last: u64) -> Result<(), NotMapped> {
    let levels = LEVELS.load(Ordering::Relaxed);
    with_domain(dev, |dom| {
        let Some((did, slpt, space)) = dom else { return Ok(()) };
        let gone = space.remove(first, last)?;
        let mut m = mem();
        for &(f, l) in &gone {
            table::unmap_run(&mut m, slpt, levels, f, l);
        }
        if !gone.is_empty() {
            invalidate_iotlb(did);
        }
        Ok(())
    })
}

/// `n` contiguous zeroed pages as DMA memory of the device `dev` (physical address = device
/// address): entered into the device's domain, so only this device reaches them. Without VT-d the
/// same as `mem::alloc_pages`. `None` without memory (pages or table pages).
pub fn dma_alloc(dev: DmaDev, n: usize) -> Option<u64> {
    let n = n.max(1);
    let a = crate::mem::alloc_pages(n)?;
    if !managed() {
        return Some(a);
    }
    let (first, last) = (a >> 12, (a >> 12) + n as u64 - 1);
    if !enter(dev, first, last) {
        crate::kprintln!("[iommu] dma_alloc: no memory for the table of {:02x}:{:02x}.{}", dev.bus, dev.dev, dev.func);
        crate::mem::free_run(a, n as u64);
        return None;
    }
    crate::apic::without_interrupts(|| ALLOCS.lock().push(Alloc { addr: a, pages: n as u64, dev }));
    Some(a)
}

/// Gives a buffer from [`dma_alloc`] back: first out of the device's domain and its IOTLB
/// invalidated on every unit, then the memory to the allocator – the device can no longer reach
/// the pages when somebody else gets them. A pointer or length that is not a buffer from
/// [`dma_alloc`] is logged and the memory kept (never freed twice, never another's pages).
pub fn dma_free(addr: u64, n: usize) {
    let n = n.max(1) as u64;
    if !managed() {
        crate::mem::free_run(addr, n);
        return;
    }
    let found = crate::apic::without_interrupts(|| {
        let mut list = ALLOCS.lock();
        let i = list.iter().position(|a| a.addr == addr && a.pages == n)?;
        Some(list.swap_remove(i).dev)
    });
    let Some(dev) = found else {
        crate::kprintln!("[iommu] dma_free {addr:#x} ({n} pages): not a DMA buffer - kept");
        return;
    };
    match leave(dev, addr >> 12, (addr >> 12) + n - 1) {
        Ok(()) => crate::mem::free_run(addr, n),
        Err(NotMapped(p)) => crate::kprintln!("[iommu] dma_free {addr:#x}: page {:#x} not mapped - kept", p << 12),
    }
}

/// Called before a driver's probe: notes the driver at the device's domain; for a driver of the
/// transition list ([`UEBERGANG`]) the domain gets the whole RAM (context entry → the shared
/// whole-RAM table, context cache and IOTLB of the domain invalidated). It keeps it until the
/// next start.
pub fn attach(d: &crate::pci::PciDev, name: &'static str) {
    if !managed() {
        return;
    }
    let listed = UEBERGANG.contains(&name);
    let switched = crate::apic::without_interrupts(|| {
        let mut doms = DOMAINS.lock();
        let dm = doms.iter_mut().find(|x| (x.bus, x.dev, x.func) == (d.bus, d.dev, d.func))?;
        dm.driver = Some(name);
        if !listed || dm.full {
            return Some(false);
        }
        dm.full = true;
        let (lo, _) = ultar_iommu::context_entry(FULL.load(Ordering::Relaxed), dm.did, 0);
        use ultar_iommu::table::Memory;
        mem().write(dm.ctx, lo);
        invalidate_context(dm.did);
        Some(true)
    });
    match (switched, listed) {
        (Some(true), true) => crate::kprintln!("[iommu] {} ({name}): whole RAM - transition list, driver not converted to dma_alloc", d.id()),
        (None, true) => crate::kprintln!("[iommu] {} ({name}): no domain of its own - transition to the whole RAM not possible, DMA may fault", d.id()),
        _ => {}
    }
}

/// `/proc/ultar/iommu`: state, transition list, every domain with what it maps.
pub fn text() -> String {
    let mut s = String::new();
    let _ = writeln!(s, "dma-schutz: {}", super::state_text());
    let _ = write!(s, "uebergang (ganzer ram, treiber nicht auf dma_alloc umgestellt):");
    for n in UEBERGANG {
        let _ = write!(s, " {n}");
    }
    let _ = writeln!(s);
    if !managed() {
        return s;
    }
    crate::apic::without_interrupts(|| {
        let shared = SHARED.lock();
        let _ = writeln!(s, "domaene {} (gemeinsam: geraete ausserhalb des scans, dma-aliasse): {} seiten", ultar_iommu::SHARED_DOMAIN, shared.1.pages());
        drop(shared);
        for d in DOMAINS.lock().iter() {
            let what = if d.full {
                String::from("ganzer ram (uebergang)")
            } else {
                alloc::format!("eigene puffer + rmrr, {} seiten", d.space.pages())
            };
            let _ = writeln!(s, "{:02x}:{:02x}.{} domaene {} {}: {what}", d.bus, d.dev, d.func, d.did, d.driver.unwrap_or("-"));
        }
        let list = ALLOCS.lock();
        let _ = writeln!(s, "dma-puffer: {} ({} seiten)", list.len(), list.iter().map(|a| a.pages).sum::<u64>());
    });
    s
}
