//! One AMD IOMMU at work: its registers, switching it on, the command buffer (every command is
//! followed by a COMPLETION_WAIT whose store the kernel waits for – an invalidation counts only when
//! the unit confirmed it), the event log (read into the kernel's fault handling) and its interrupt.

use super::super::{flush_range, zero_page};
use super::hw;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_iommu::fault::Fault;
use ultar_iommu::inval::Unconfirmed;

/// A unit that switched on: where its rings are and how far the kernel got.
struct Run {
    base: u64,
    /// Command buffer (one page) and the byte offset of the next command.
    cmd: u64,
    tail: u64,
    /// The word the unit stores the completion number to, and the last number asked for.
    sem: u64,
    seq: u64,
}

/// The command side of every unit that is on.
static RUNS: spin::Mutex<Vec<Run>> = spin::Mutex::new(Vec::new());
/// The event side: (register base, event log).
static LOGS: spin::Mutex<Vec<(u64, u64)>> = spin::Mutex::new(Vec::new());
/// Events lost by an overflow of an event log.
static LOST: AtomicU64 = AtomicU64::new(0);
/// Commands per COMPLETION_WAIT (the ring holds 256 entries).
const CHUNK: usize = 120;
/// Polls of the completion word before an invalidation counts as not confirmed.
const TRIES: u32 = 1_000_000;

fn rd64(base: u64, off: u64) -> u64 {
    // SAFETY: `base` is the register block the IVRS names, identity-mapped uncached (`enable`,
    // MMIO_LEN bytes); aligned 64-bit access inside it.
    unsafe { core::ptr::read_volatile((base + off) as *const u64) }
}

fn wr64(base: u64, off: u64, v: u64) {
    // SAFETY: as in `rd64`.
    unsafe { core::ptr::write_volatile((base + off) as *mut u64, v) }
}

fn rd_mem(addr: u64) -> u64 {
    // SAFETY: `addr` lies in a ring or completion page from `zero_page`/`alloc_pages` (identity-mapped
    // kernel memory the unit writes to); aligned.
    unsafe { core::ptr::read_volatile(addr as *const u64) }
}

fn wr_mem(addr: u64, v: u64) {
    // SAFETY: as in `rd_mem`.
    unsafe { core::ptr::write_volatile(addr as *mut u64, v) }
}

/// The extended feature register of the unit at `base` (0 where the unit has none).
pub(super) fn efr(base: u64) -> u64 {
    rd64(base, hw::EFR)
}

fn wait(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..TRIES {
        if done() {
            return true;
        }
        crate::arch::pause();
    }
    false
}

/// Puts `cmds` and a COMPLETION_WAIT into the ring and waits for the store: `Ok` only when the unit
/// confirmed that every command is done. The ring is empty at the start (each call waits).
fn one(r: &mut Run, cmds: &[[u64; 2]]) -> Result<(), Unconfirmed> {
    r.seq += 1;
    let wait_cmd = hw::completion_wait(r.sem, r.seq);
    for c in cmds.iter().chain(core::iter::once(&wait_cmd)) {
        wr_mem(r.cmd + r.tail, c[0]);
        wr_mem(r.cmd + r.tail + 8, c[1]);
        r.tail = hw::ring_next(r.tail, hw::CMD_LOG2);
    }
    flush_range(r.cmd, 4096);
    wr64(r.base, hw::CMD_TAIL, r.tail);
    let base = r.base;
    let mut stopped = false;
    let ok = wait(|| {
        stopped = rd64(base, hw::STATUS) & hw::ST_CMD_RUN == 0;
        stopped || rd_mem(r.sem) == r.seq
    });
    if ok && rd_mem(r.sem) == r.seq {
        return Ok(());
    }
    crate::kprintln!("[iommu] AMD-Vi unit {base:#x}: commands not confirmed ({})", if stopped { "the command buffer stopped" } else { "timeout" });
    Err(if stopped { Unconfirmed::Ignored } else { Unconfirmed::Timeout })
}

fn submit(r: &mut Run, cmds: &[[u64; 2]]) -> Result<(), Unconfirmed> {
    if cmds.is_empty() {
        return one(r, &[]);
    }
    for chunk in cmds.chunks(CHUNK) {
        one(r, chunk)?;
    }
    Ok(())
}

/// The commands on every unit that is on; `Err` when one unit did not confirm them.
pub(super) fn on_every_unit(cmds: &[[u64; 2]]) -> Result<(), Unconfirmed> {
    crate::apic::without_interrupts(|| {
        let mut r = Ok(());
        for run in RUNS.lock().iter_mut() {
            r = r.and(submit(run, cmds));
        }
        r
    })
}

/// Empties every cache of a unit that may hold entries of the firmware's time: device table,
/// interrupt tables and pages of every domain in use. One command where the unit offers it.
fn flush_everything(r: &mut Run, dids: &[u16], reqs: &[u16]) -> Result<(), Unconfirmed> {
    if efr(r.base) & hw::EFR_IA != 0 {
        // the first covers the others; QEMU from 10.2 on (`dma-remap=on`) translates for a device only after its own entry
        // was named, and let its DMA through untranslated until then
        let own = reqs.iter().map(|&id| hw::inval_dte(id));
        return submit(r, &core::iter::once(hw::inval_all()).chain(own).collect::<Vec<_>>());
    }
    let mut cmds: Vec<[u64; 2]> = Vec::with_capacity(2 * CHUNK);
    for id in 0..=u16::MAX {
        cmds.push(hw::inval_dte(id));
        cmds.push(hw::inval_irt(id));
        if cmds.len() >= 2 * CHUNK {
            submit(r, &cmds)?;
            cmds.clear();
        }
    }
    cmds.extend(dids.iter().map(|&d| hw::inval_domain(d)));
    submit(r, &cmds)
}

/// Stops what the firmware left running and points the unit at the kernel's tables and rings.
fn take_over(base: u64, devtab: u64) -> Result<Run, &'static str> {
    wr64(base, hw::CONTROL, 0);
    if !wait(|| rd64(base, hw::STATUS) & (hw::ST_CMD_RUN | hw::ST_EVT_RUN) == 0) {
        return Err("command buffer or event log of the firmware did not stop");
    }
    // an exclusion range lets DMA bypass translation: never
    wr64(base, hw::EXCL_BASE, 0);
    wr64(base, hw::EXCL_LIMIT, 0);
    wr64(base, hw::DEV_TABLE, hw::dev_table_reg(devtab));
    let (Some(cmd), Some(sem), Some(evt)) = (zero_page(), zero_page(), crate::mem::alloc_pages(1 << (hw::EVT_LOG2 - 8))) else {
        return Err("no memory for the command buffer or the event log");
    };
    wr64(base, hw::CMD_BASE, hw::ring_reg(cmd, hw::CMD_LOG2));
    wr64(base, hw::CMD_HEAD, 0);
    wr64(base, hw::CMD_TAIL, 0);
    wr64(base, hw::EVT_BASE, hw::ring_reg(evt, hw::EVT_LOG2));
    wr64(base, hw::EVT_HEAD, 0);
    wr64(base, hw::EVT_TAIL, 0);
    wr64(base, hw::STATUS, hw::ST_EVT_OVERFLOW | hw::ST_EVT_INT | hw::ST_COMP_INT);
    // translation goes on together with the rings: the device table is complete (every id at a
    // domain, never V = 0), and some units (QEMU's model) run commands only while translating;
    // the caches are emptied right after, before any driver binds
    wr64(base, hw::CONTROL, hw::CMD_BUF_EN | hw::EVT_LOG_EN | hw::COHERENT | hw::INV_TIMEOUT_1S | hw::IOMMU_EN);
    if rd64(base, hw::CONTROL) & hw::IOMMU_EN == 0 {
        return Err("translation not enabled (IommuEn stays clear)");
    }
    crate::apic::without_interrupts(|| LOGS.lock().push((base, evt)));
    Ok(Run { base, cmd, tail: 0, sem, seq: 0 })
}

/// Switches the unit `u` on with the device table at `devtab`; `Ok(true)` when it may cache
/// entries that are not present (entering a page then needs an invalidation too).
pub(super) fn enable(u: &hw::Unit, devtab: u64, (dids, reqs): (&[u16], &[u16])) -> Result<bool, &'static str> {
    let base = u.base;
    crate::paging::map_identity(base & !0xfff, (base & !0xfff) + hw::MMIO_LEN, true);
    let mut r = take_over(base, devtab)?;
    // a unit whose caches may still hold the firmware's entries stays on (translating with the
    // kernel's tables is safer than off) but counts as off: its devices get no driver
    flush_everything(&mut r, dids, reqs).map_err(|_| "flushing the caches not confirmed")?;
    crate::apic::without_interrupts(|| RUNS.lock().push(r));
    let (bus, dev, func) = ((u.devid >> 8) as u8, ((u.devid >> 3) & 0x1f) as u8, (u.devid & 7) as u8);
    let head = if u.cap >= 0x40 && u.cap < 0x100 { crate::pci::read32(bus, dev, func, u.cap as u8) } else { 0 };
    Ok(head & hw::CAP_NP_CACHE != 0)
}

/// Takes every event the units logged since the last look and hands it over as a fault record.
/// Called with interrupts off (the fault event or a poll).
pub(in super::super) fn take_events(push: &mut dyn FnMut(Fault)) {
    let mask = (hw::ENTRY << hw::EVT_LOG2) - 1;
    for &(base, evt) in LOGS.lock().iter() {
        let tail = rd64(base, hw::EVT_TAIL) & mask;
        let mut head = rd64(base, hw::EVT_HEAD) & mask;
        while head != tail {
            let (lo, hi) = (rd_mem(evt + head), rd_mem(evt + head + 8));
            if let Some(e) = hw::event(lo, hi) {
                push(e.fault());
            }
            head = hw::ring_next(head, hw::EVT_LOG2);
        }
        wr64(base, hw::EVT_HEAD, head);
        let st = rd64(base, hw::STATUS);
        if st & hw::ST_EVT_OVERFLOW != 0 {
            // full: the unit stopped logging; start the log again from its beginning
            LOST.fetch_add(1, Ordering::Relaxed);
            let ctl = rd64(base, hw::CONTROL);
            wr64(base, hw::CONTROL, ctl & !hw::EVT_LOG_EN);
            wr64(base, hw::EVT_HEAD, 0);
            wr64(base, hw::EVT_TAIL, 0);
            wr64(base, hw::STATUS, hw::ST_EVT_OVERFLOW);
            wr64(base, hw::CONTROL, ctl);
        }
        wr64(base, hw::STATUS, hw::ST_EVT_INT);
    }
}

/// The event interrupt of every unit on or off (off during an event flood).
pub(in super::super) fn event_interrupt(on: bool) {
    for &(base, _) in LOGS.lock().iter() {
        let ctl = rd64(base, hw::CONTROL);
        wr64(base, hw::CONTROL, if on { ctl | hw::EVT_INT_EN } else { ctl & !hw::EVT_INT_EN });
    }
}

/// The fault event: the units signal new events through their own MSI (its message goes through
/// the unit's interrupt table like any device's).
pub(super) fn arm(devs: &[crate::pci::PciDev]) {
    let own: Vec<u16> = super::IVRS.lock().iter().filter(|(_, on)| *on).map(|(u, _)| u.devid).collect();
    super::super::fault::arm_with(|vector| {
        let apic = crate::apic::id();
        let mut n = 0;
        for d in devs.iter().filter(|d| own.contains(&hw::devid(d.bus, d.dev, d.func))) {
            if crate::msi::program_msi(d, vector, apic).is_ok() {
                n += 1;
            }
        }
        if n > 0 {
            crate::apic::without_interrupts(|| event_interrupt(true));
        }
        n
    });
}

/// One line per unit with its status, and how many event log overflows there were.
pub(super) fn report() {
    let runs: Vec<u64> = crate::apic::without_interrupts(|| RUNS.lock().iter().map(|r| r.base).collect());
    for base in runs {
        crate::kprintln!(
            "[iommu] AMD-Vi unit {base:#x}: status {:#x} control {:#x}, event log overflows {}",
            rd64(base, hw::STATUS),
            rd64(base, hw::CONTROL),
            LOST.load(Ordering::Relaxed)
        );
    }
}
