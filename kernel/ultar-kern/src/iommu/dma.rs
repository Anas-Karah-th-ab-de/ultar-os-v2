//! DMA-Puffer je Gerät (OFFEN-PLAN 7.12): jede Gerätedomäne bildet nur die Puffer ab, die ihr
//! Treiber über [`dma_alloc`] bekommen hat (oder als fremden Speicher über [`dma_map`] eingetragen
//! hat), dazu die RMRR-Bereiche, die die Firmware für dieses Gerät nennt. [`dma_alloc`] trägt die
//! Seiten (Identität, IOVA = phys) in die zweite Ebene der Gerätedomäne ein, [`dma_free`] trägt
//! sie aus, leert die IOTLB der Domäne auf jeder Einheit und gibt den Speicher **nur dann** frei,
//! wenn jede Einheit die Leerung bestätigt hat (fail-closed): sonst bleibt er in der Quarantäne,
//! bis eine spätere Leerung derselben Domäne bestätigt ist. Die Buchhaltung (Seiten mit
//! Nutzerzahl), das Ein-/Austragen in der Tabelle und die Auswertung der Invalidierungsregister
//! sind `ultar_iommu::space`, `ultar_iommu::table` und `ultar_iommu::inval` (host-getestet).
//!
//! Kein Gerät bekommt pauschal den RAM: die Übergangsliste (Treiber ohne Gerätebezug, deren
//! Domäne den ganzen RAM abbildete) ist seit 06.12.2026 leer und entfernt. Sichtbar im Protokoll
//! und in `/proc/ultar/iommu` ([`text`]).

use super::{rd64, state, wr64, State, UNITS};
use super::{CAP, DOMAINS, ECAP, FLUSH, LEVELS, ROOT, SHARED};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_iommu::inval::{self, Quarantine, Unconfirmed};
use ultar_iommu::space::{NotMapped, Space};
use ultar_iommu::table;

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
        DmaDev {
            bus: d.bus,
            dev: d.dev,
            func: d.func,
        }
    }

    /// The device at `bus:dev.func` (a driver that keeps only the address).
    pub fn at(bus: u8, dev: u8, func: u8) -> Self {
        DmaDev { bus, dev, func }
    }
}

/// Why [`dma_unmap`] did not end with the pages unreachable for the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnmapError {
    /// A page of the range was not entered for the device: nothing changed.
    NotMapped(u64),
    /// The pages left the table, but a unit did not confirm the IOTLB invalidation; the device's
    /// bus mastering was switched off ([`stop_device`]), so it cannot use a cached translation.
    Unconfirmed,
}

/// One buffer [`dma_alloc`] handed out (only while domains are in force).
struct Alloc {
    addr: u64,
    pages: u64,
    dev: DmaDev,
}

static ALLOCS: spin::Mutex<Vec<Alloc>> = spin::Mutex::new(Vec::new());
/// Buffers whose invalidation no unit confirmed: never back to the allocator until an
/// invalidation of their domain is confirmed (`ultar_iommu::inval::Quarantine`).
static QUARANTINE: spin::Mutex<Quarantine> = spin::Mutex::new(Quarantine::new());
/// Invalidations (context cache or IOTLB) that a unit did not confirm, since the start.
static UNCONFIRMED: AtomicU64 = AtomicU64::new(0);
/// Devices whose bus mastering the kernel switched off after an unconfirmed invalidation of
/// foreign memory ([`stop_device`]).
static STOPPED: spin::Mutex<Vec<DmaDev>> = spin::Mutex::new(Vec::new());
/// Check of the fail-closed path ([`check_quarantine`]): the next invalidation counts as not
/// confirmed. Only ever makes the kernel hold more memory, never less.
static FORCE_UNCONFIRMED: AtomicBool = AtomicBool::new(false);

/// Whether per-device tables are in force (VT-d on, tables built).
fn managed() -> bool {
    matches!(state(), State::Partial | State::Complete) && ROOT.load(Ordering::Relaxed) != 0
}

/// Whether DMA of `dev` goes through a domain of its own: VT-d tables in force and the unit that
/// translates the device switched on. A driver process gets a device only then (`svcdev/pci.rs`).
pub fn isolates(dev: DmaDev) -> bool {
    managed() && super::dma_blocked(dev.bus, dev.dev, dev.func).is_none()
}

fn mem() -> super::tables::Phys {
    super::tables::Phys {
        flush: FLUSH.load(Ordering::Relaxed),
    }
}

/// Polls (at most this often, with a pause between) for a unit to finish an invalidation: some
/// milliseconds; a unit needs microseconds.
const INVALIDATION_TRIES: u32 = 1_000_000;

/// Waits until the unit at `base` finished the invalidation in the 64-bit register `off` and
/// checks that it carried it out ([`inval::iotlb_status`] / [`inval::context_status`]: busy bit
/// clear **and** a granularity reported). `Err`: not confirmed – a cached entry may survive.
fn wait_done(
    base: u64,
    off: u64,
    status: fn(u64) -> Option<Result<(), Unconfirmed>>,
) -> Result<(), Unconfirmed> {
    let r = inval::wait(
        INVALIDATION_TRIES,
        || rd64(base, off),
        status,
        crate::arch::pause,
    );
    if let Err(e) = r {
        crate::kprintln!("[iommu] unit {base:#x}: invalidation at {off:#x} not confirmed ({e:?})");
    }
    r
}

/// Flushes the unit's write buffer where it needs that (CAP.RWBF) before an invalidation; `Err`
/// when the unit does not confirm the flush (GSTS.WBFS stays set): table writes may not have
/// reached it.
fn flush_write_buffer(base: u64) -> Result<(), Unconfirmed> {
    if rd64(base, CAP) & (1 << 4) == 0 {
        return Ok(());
    }
    super::gcmd(base, 1 << 27, 0);
    for _ in 0..100_000 {
        if super::rd32(base, super::GSTS) & (1 << 27) == 0 {
            return Ok(());
        }
        crate::arch::pause();
    }
    crate::kprintln!("[iommu] unit {base:#x}: write buffer flush not confirmed");
    Err(Unconfirmed::Timeout)
}

/// The outcome of one invalidation over every unit that is on: `Ok` only when each confirmed.
/// Counts failures and honours the check switch ([`FORCE_UNCONFIRMED`]).
fn outcome(r: Result<(), Unconfirmed>) -> Result<(), Unconfirmed> {
    let r = if FORCE_UNCONFIRMED.swap(false, Ordering::Relaxed) {
        Err(Unconfirmed::Timeout)
    } else {
        r
    };
    if r.is_err() {
        UNCONFIRMED.fetch_add(1, Ordering::Relaxed);
    }
    r
}

/// Domain-selective IOTLB invalidation (IIRG = 10, DID in bits 47:32) on every unit that is on,
/// draining reads and writes where the unit can (CAP.DRD/DWD). `Ok` only when every unit confirmed
/// it: then no translation of the domain's removed pages is left in a unit. Every unit gets the
/// request even when an earlier one failed.
fn invalidate_iotlb(did: u16) -> Result<(), Unconfirmed> {
    let mut r = Ok(());
    for u in UNITS.lock().iter().filter(|u| u.on) {
        let cap = rd64(u.base, CAP);
        let iro = ((rd64(u.base, ECAP) >> 8) & 0x3ff) * 16;
        let (dr, dw) = (cap & (1 << 55) != 0, cap & (1 << 54) != 0);
        let one = flush_write_buffer(u.base).and_then(|()| {
            match super::qi::submit(u.base, &[ultar_iommu::qi::iotlb_domain(did, dr, dw)]) {
                Some(r) => r,
                None => {
                    wr64(u.base, iro + 8, inval::iotlb_domain(did, dr, dw));
                    wait_done(u.base, iro + 8, inval::iotlb_status)
                }
            }
        });
        r = r.and(one);
    }
    outcome(r)
}

/// Runs `f` on the domain of `dev` (domain id, table, bookkeeping) with interrupts off and the
/// tables locked. A device without a domain of its own uses the shared one.
fn with_domain<R>(dev: DmaDev, f: impl FnOnce((u16, u64, &mut Space)) -> R) -> R {
    crate::apic::without_interrupts(|| {
        let mut doms = DOMAINS.lock();
        if let Some(d) = doms
            .iter_mut()
            .find(|d| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func))
        {
            return f((d.did, d.slpt, &mut d.space));
        }
        drop(doms);
        let mut shared = SHARED.lock();
        let (slpt, space) = &mut *shared;
        f((ultar_iommu::SHARED_DOMAIN, *slpt, space))
    })
}

/// Enters the runs of pages `runs` (`(first, last)`, page numbers) into the domain of `dev`, with
/// one IOTLB invalidation at the end where the unit needs it; `false` without table memory (then
/// nothing changed).
fn enter(dev: DmaDev, runs: &[(u64, u64)]) -> bool {
    let levels = LEVELS.load(Ordering::Relaxed);
    let done = with_domain(dev, |(did, slpt, space)| {
        let mut m = mem();
        let mut entered: Vec<(u64, u64, Vec<(u64, u64)>)> = Vec::new();
        for &(first, last) in runs.iter().filter(|r| r.0 <= r.1) {
            let fresh = space.add(first, last);
            if let Some(i) = fresh
                .iter()
                .position(|&(f, l)| table::map_run(&mut m, slpt, levels, f, l).is_none())
            {
                // undo this run and every run before it
                entered.push((first, last, fresh[..i].to_vec()));
                for (f0, l0, made) in entered.iter().rev() {
                    for &(f, l) in made {
                        table::unmap_run(&mut m, slpt, levels, f, l);
                    }
                    let _ = space.remove(*f0, *l0);
                }
                return None;
            }
            entered.push((first, last, fresh));
        }
        // caching mode (CAP.CM, e.g. QEMU): the unit may cache "not present" – invalidate after
        // entering, too. Not confirmed: the device may fault on the new pages (it reaches nothing
        // it should not), so the buffer stays; a confirmed one releases held buffers.
        let fresh = entered.iter().any(|e| !e.2.is_empty());
        let caching = fresh && super::CACHING.load(Ordering::Relaxed);
        Some((caching && invalidate_iotlb(did).is_ok()).then_some(did))
    });
    match done {
        Some(confirmed) => {
            if let Some(did) = confirmed {
                release_held(did);
            }
            true
        }
        None => false,
    }
}

/// What [`leave`] left behind.
enum Left {
    /// Every page lost its last user, and every unit confirmed the IOTLB invalidation of the
    /// domain: the device can no longer reach them.
    Gone(u16),
    /// A page keeps another user in the domain (a second mapping of the same page): the device
    /// still reaches it. With the domain id when pages did leave and the invalidation was
    /// confirmed.
    Shared(Option<u16>),
    /// The pages left the table, but a unit did not confirm the invalidation: a cached
    /// translation may survive (domain id).
    Unconfirmed(u16),
}

/// Removes the runs of pages `runs` from the domain of `dev` and invalidates its IOTLB **once**
/// for all of them. A run that is not wholly mapped there stays as it is (its first unmapped page
/// is the second value); the others are taken out. After a confirmed invalidation the held
/// buffers of the domain go back to the allocator (outside the lock of the domains).
fn leave(dev: DmaDev, runs: &[(u64, u64)]) -> (Left, Option<NotMapped>) {
    let levels = LEVELS.load(Ordering::Relaxed);
    let (left, missing) = with_domain(dev, |(did, slpt, space)| {
        let mut m = mem();
        let (mut asked, mut taken, mut missing) = (0u64, 0u64, None);
        for &(first, last) in runs.iter().filter(|r| r.0 <= r.1) {
            asked += last - first + 1;
            match space.remove(first, last) {
                Ok(gone) => {
                    for &(f, l) in &gone {
                        table::unmap_run(&mut m, slpt, levels, f, l);
                        taken += l - f + 1;
                    }
                }
                Err(e) => missing = missing.or(Some(e)),
            }
        }
        if taken == 0 {
            return (Left::Shared(None), missing);
        }
        let left = match invalidate_iotlb(did) {
            Err(_) => Left::Unconfirmed(did),
            Ok(()) if taken == asked => Left::Gone(did),
            Ok(()) => Left::Shared(Some(did)),
        };
        (left, missing)
    });
    if let Left::Gone(did) | Left::Shared(Some(did)) = left {
        release_held(did);
    }
    (left, missing)
}

/// The quarantine went over [`inval::HELD_LIMIT_PAGES`] with a buffer of `dev`: bus mastering of
/// the device off (read back, so it issues no DMA and uses no cached translation any more), then
/// the buffers of its domain go back to the allocator. Bounded memory instead of waiting forever
/// for a unit that does not confirm. The shared domain is the exception: other devices reach its
/// pages too, so its buffers stay held (the device is still stopped).
fn over_limit(dev: DmaDev, did: u16) {
    if did == ultar_iommu::SHARED_DOMAIN {
        crate::kprintln!(
            "[iommu] quarantine over its limit with a buffer of the shared domain: device {:02x}:{:02x}.{} stopped, buffers stay held",
            dev.bus,
            dev.dev,
            dev.func
        );
        stop_device(dev);
        return;
    }
    crate::kprintln!(
        "[iommu] quarantine over its limit ({} pages): device {:02x}:{:02x}.{} stopped, its held buffers released",
        inval::HELD_LIMIT_PAGES,
        dev.bus,
        dev.dev,
        dev.func
    );
    stop_device(dev);
    release_held(did);
}

/// Gives the held buffers of domain `did` back to the allocator: an invalidation of the domain
/// was just confirmed on every unit, which dropped their cached translations, too.
fn release_held(did: u16) {
    let back = crate::apic::without_interrupts(|| QUARANTINE.lock().release(did));
    for (addr, pages) in back {
        crate::kprintln!("[iommu] domain {did}: held buffer {addr:#x} ({pages} pages) released after a confirmed invalidation");
        crate::mem::free_run(addr, pages);
    }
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
    if !enter(dev, &[(a >> 12, (a >> 12) + n as u64 - 1)]) {
        crate::kprintln!(
            "[iommu] dma_alloc: no memory for the table of {:02x}:{:02x}.{}",
            dev.bus,
            dev.dev,
            dev.func
        );
        crate::mem::free_run(a, n as u64);
        return None;
    }
    crate::apic::without_interrupts(|| {
        ALLOCS.lock().push(Alloc {
            addr: a,
            pages: n as u64,
            dev,
        })
    });
    Some(a)
}

/// Gives a buffer from [`dma_alloc`] back: first out of the device's domain and its IOTLB
/// invalidated on every unit, then the memory to the allocator – the device can no longer reach
/// the pages when somebody else gets them. **Fail-closed:** when a unit does not confirm the
/// invalidation, the memory is held ([`QUARANTINE`]) instead of freed, until a later invalidation
/// of the same domain is confirmed. A pointer or length that is not a buffer from [`dma_alloc`]
/// is logged and the memory kept (never freed twice, never another's pages); so is a buffer whose
/// page still has another user in the domain.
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
    match leave(dev, &[(addr >> 12, (addr >> 12) + n - 1)]) {
        (_, Some(NotMapped(p))) => crate::kprintln!(
            "[iommu] dma_free {addr:#x}: page {:#x} not mapped - kept",
            p << 12
        ),
        (Left::Gone(_), None) => crate::mem::free_run(addr, n),
        (Left::Shared(_), None) => crate::kprintln!(
            "[iommu] dma_free {addr:#x} ({n} pages): a page is still mapped for the device - kept"
        ),
        (Left::Unconfirmed(did), None) => {
            crate::kprintln!("[iommu] dma_free {addr:#x} ({n} pages): invalidation of domain {did} not confirmed - held, not freed");
            if crate::apic::without_interrupts(|| QUARANTINE.lock().hold(did, addr, n)) {
                over_limit(dev, did);
            }
        }
    }
}

/// Enters memory the driver did not get from [`dma_alloc`] (pages of a program's buffer the
/// device shall reach) into the domain of `dev`: the runs of 4 KiB pages `runs` (`(first, last)`,
/// page numbers; `ultar_iommu::space::runs_of` makes them from a page list). Counted per page, so
/// a page entered twice stays until the last [`dma_unmap`]. The caller keeps the memory alive until
/// [`dma_unmap`] returned. `false` without table memory (then nothing changed). Without VT-d:
/// nothing to do.
pub fn dma_map(dev: DmaDev, runs: &[(u64, u64)]) -> bool {
    !managed() || enter(dev, runs)
}

/// Takes runs entered with [`dma_map`] out of the domain of `dev` again, with one IOTLB
/// invalidation for all of them. `Ok`: the device can no longer reach them (or still can through
/// another mapping of its own) – the memory may go back to its owner. `Err(Unconfirmed)`: a unit
/// did not confirm the invalidation; the device's bus mastering is off ([`stop_device`]), so a
/// cached translation cannot be used either – the caller should still keep the memory if it can.
/// `Err(NotMapped)`: a run was not entered completely – it stays as it was (the others are out),
/// so its other pages may still be reachable: bus mastering is off as well (a bookkeeping fault).
pub fn dma_unmap(dev: DmaDev, runs: &[(u64, u64)]) -> Result<(), UnmapError> {
    if !managed() {
        return Ok(());
    }
    let (left, missing) = leave(dev, runs);
    if let Left::Unconfirmed(did) = left {
        crate::kprintln!(
            "[iommu] dma_unmap ({} run(s)): invalidation of domain {did} not confirmed - bus mastering of {:02x}:{:02x}.{} off",
            runs.len(),
            dev.bus,
            dev.dev,
            dev.func
        );
        stop_device(dev);
        return Err(UnmapError::Unconfirmed);
    }
    match missing {
        // a run with a page that is not mapped stays as it was (`Space::remove`), so other pages
        // of it may still be reachable – and the caller gives the memory back all the same
        Some(NotMapped(p)) => {
            crate::kprintln!(
                "[iommu] dma_unmap: page {:#x} not mapped for {:02x}:{:02x}.{} - bus mastering off",
                p << 12,
                dev.bus,
                dev.dev,
                dev.func
            );
            stop_device(dev);
            Err(UnmapError::NotMapped(p))
        }
        None => Ok(()),
    }
}

/// Switches bus mastering of `dev` off (PCI command register bit 2): the device issues no DMA
/// any more. The last resort when foreign memory leaves a domain without a confirmed
/// invalidation and its owner cannot keep it. Until the next start.
pub fn stop_device(dev: DmaDev) {
    let cmd = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & 0xffff;
    // the upper half is the status register (write 1 to clear): write zeroes there
    crate::pci::write32(dev.bus, dev.dev, dev.func, 4, cmd & !(1 << 2));
    // read back: the write has reached the device
    let now = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & 0xffff;
    crate::kprintln!("[iommu] {:02x}:{:02x}.{}: bus mastering off (command {cmd:#x} -> {now:#x}) - no DMA until the next start", dev.bus, dev.dev, dev.func);
    crate::apic::without_interrupts(|| {
        let mut list = STOPPED.lock();
        if !list.contains(&dev) {
            list.push(dev);
        }
    });
}

/// Check of the fail-closed path on a running system (console `iommu quarantaene`): a buffer in
/// the domain of the first device with a domain of its own, whose invalidation counts as not
/// confirmed, must be held; the next confirmed invalidation of the domain must release it. The
/// device itself is not told about the buffers. A line with the outcome.
pub fn check_quarantine() -> String {
    let first = crate::apic::without_interrupts(|| {
        DOMAINS
            .lock()
            .first()
            .map(|d| DmaDev::at(d.bus, d.dev, d.func))
    });
    let (true, Some(dev)) = (managed(), first) else {
        return String::from("iommu quarantaene: keine geraetedomaenen (vt-d aus)");
    };
    let held_before = crate::apic::without_interrupts(|| QUARANTINE.lock().len());
    let Some(a) = dma_alloc(dev, 1) else {
        return String::from("iommu quarantaene: kein speicher");
    };
    FORCE_UNCONFIRMED.store(true, Ordering::Relaxed);
    dma_free(a, 1);
    FORCE_UNCONFIRMED.store(false, Ordering::Relaxed);
    let held = crate::apic::without_interrupts(|| QUARANTINE.lock().len()) == held_before + 1;
    // a second buffer of the same device, freed with a confirmed invalidation: releases the first
    let released = match dma_alloc(dev, 1) {
        Some(b) => {
            dma_free(b, 1);
            crate::apic::without_interrupts(|| QUARANTINE.lock().len()) == held_before
        }
        None => false,
    };
    alloc::format!(
        "iommu quarantaene: unbestaetigt {} gehalten, bestaetigt {}",
        if held { "->" } else { "-> NICHT" },
        if released {
            "-> freigegeben (ok)"
        } else {
            "-> NICHT freigegeben"
        }
    )
}

/// The virtio-rng with a domain of its own (the device the checks may stop), if there is one.
fn rng() -> Option<DmaDev> {
    crate::apic::without_interrupts(|| {
        DOMAINS
            .lock()
            .iter()
            .find(|d| d.driver == Some("virtio-rng"))
            .map(|d| DmaDev::at(d.bus, d.dev, d.func))
    })
}

/// Check of the quarantine's limit (console `iommu grenze`, CI in QEMU, plan 4.5): a buffer of
/// virtio-rng one page larger than [`inval::HELD_LIMIT_PAGES`] whose invalidation counts as not
/// confirmed must stop the device and leave nothing of its domain held. virtio-rng only (stopped
/// until the next start). A line with the outcome.
pub fn check_limit() -> String {
    let (true, Some(dev)) = (managed(), rng()) else {
        return String::from("iommu grenze: kein virtio-rng mit eigener domaene");
    };
    let held_before = crate::apic::without_interrupts(|| QUARANTINE.lock().pages());
    let n = inval::HELD_LIMIT_PAGES as usize + 1;
    let Some(a) = dma_alloc(dev, n) else {
        return String::from("iommu grenze: kein speicher");
    };
    FORCE_UNCONFIRMED.store(true, Ordering::Relaxed);
    dma_free(a, n);
    FORCE_UNCONFIRMED.store(false, Ordering::Relaxed);
    let held = crate::apic::without_interrupts(|| QUARANTINE.lock().pages());
    let off = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & (1 << 2) == 0;
    let listed = crate::apic::without_interrupts(|| STOPPED.lock().contains(&dev));
    let ok = held == held_before && off && listed;
    alloc::format!(
        "iommu grenze: {n} seiten unbestaetigt -> gehalten {held} seiten (vorher {held_before}), bus-master {}{}",
        if off && listed { "aus" } else { "NICHT aus" },
        if ok { " (ok)" } else { "" }
    )
}

/// Check of the fail-closed path for foreign memory (console `iommu fehlertest`, CI in QEMU): a
/// page entered for virtio-rng with [`dma_map`] whose removal counts as not confirmed must end
/// with an error and the device's bus mastering off. Only virtio-rng is used for it (it is
/// stopped until the next start); without it nothing happens. A line with the outcome.
pub fn check_stop() -> String {
    let (true, Some(dev)) = (managed(), rng()) else {
        return String::from("iommu fehlertest: kein virtio-rng mit eigener domaene");
    };
    let Some(page) = crate::mem::alloc_pages(1) else {
        return String::from("iommu fehlertest: kein speicher");
    };
    if !dma_map(dev, &[(page >> 12, page >> 12)]) {
        crate::mem::free_run(page, 1);
        return String::from("iommu fehlertest: kein tabellenspeicher");
    }
    FORCE_UNCONFIRMED.store(true, Ordering::Relaxed);
    let r = dma_unmap(dev, &[(page >> 12, page >> 12)]);
    FORCE_UNCONFIRMED.store(false, Ordering::Relaxed);
    let refused = matches!(r, Err(UnmapError::Unconfirmed));
    let off = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & (1 << 2) == 0;
    let listed = crate::apic::without_interrupts(|| STOPPED.lock().contains(&dev));
    // bus mastering is off: the page may go back
    crate::mem::free_run(page, 1);
    alloc::format!(
        "iommu fehlertest: unbestaetigtes austragen {} fehler, bus-master {}{}",
        if refused { "->" } else { "-> KEIN" },
        if off && listed { "aus" } else { "NICHT aus" },
        if refused && off && listed {
            " (ok)"
        } else {
            ""
        }
    )
}

/// Called before a driver's probe: notes the driver at the device's domain (shown by [`text`] and
/// with every DMA fault).
pub fn attach(d: &crate::pci::PciDev, name: &'static str) {
    if !managed() {
        return;
    }
    crate::apic::without_interrupts(|| {
        if let Some(dm) = DOMAINS
            .lock()
            .iter_mut()
            .find(|x| (x.bus, x.dev, x.func) == (d.bus, d.dev, d.func))
        {
            dm.driver = Some(name);
        }
    });
}

/// `/proc/ultar/iommu`: state, every domain with what it maps, held buffers, stopped devices.
pub fn text() -> String {
    let mut s = String::new();
    let _ = writeln!(s, "dma-schutz: {}", super::state_text());
    let _ = writeln!(s, "unterbrechungs-umleitung: {}", super::ir::text());
    let _ = writeln!(
        s,
        "verirrte unterbrechungen: {}",
        crate::trap::STRAY.load(core::sync::atomic::Ordering::Relaxed)
    );
    let _ = writeln!(
        s,
        "ganzer ram fuer ein geraet: nie (nur eigene puffer, eingetragener fremder speicher, rmrr)"
    );
    if !managed() {
        return s;
    }
    crate::apic::without_interrupts(|| {
        let shared = SHARED.lock();
        let _ = writeln!(
            s,
            "domaene {} (gemeinsam: geraete ausserhalb des scans, dma-aliasse): {} seiten",
            ultar_iommu::SHARED_DOMAIN,
            shared.1.pages()
        );
        drop(shared);
        for d in DOMAINS.lock().iter() {
            let _ = writeln!(
                s,
                "{:02x}:{:02x}.{} domaene {} {}: eigene puffer + rmrr, {} seiten",
                d.bus,
                d.dev,
                d.func,
                d.did,
                d.driver.unwrap_or("-"),
                d.space.pages()
            );
        }
        let list = ALLOCS.lock();
        let _ = writeln!(
            s,
            "dma-puffer: {} ({} seiten)",
            list.len(),
            list.iter().map(|a| a.pages).sum::<u64>()
        );
        drop(list);
        let q = QUARANTINE.lock();
        let _ = writeln!(s, "invalidierung unbestaetigt: {}; zurueckgehalten (nicht freigegeben): {} puffer ({} seiten)", UNCONFIRMED.load(Ordering::Relaxed), q.len(), q.pages());
        drop(q);
        let stopped = STOPPED.lock();
        if !stopped.is_empty() {
            let _ = write!(s, "dma gestoppt (bus-master aus):");
            for d in stopped.iter() {
                let _ = write!(s, " {:02x}:{:02x}.{}", d.bus, d.dev, d.func);
            }
            let _ = writeln!(s);
        }
    });
    let _ = writeln!(s, "{}", super::fault::line());
    s
}
