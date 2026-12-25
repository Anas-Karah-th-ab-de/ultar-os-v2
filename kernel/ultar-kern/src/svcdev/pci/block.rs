//! Block bridge: the driver process of a disk controller serves the kernel's block layer. The
//! process announces a disk (`UPCI_BLK_ATTACH`), fetches the next request (`UPCI_BLK_NEXT`) and
//! reports its end (`UPCI_BLK_DONE`); bit 61 of the handle's `read` mask says that a request waits.
//!
//! The block layer asks from kernel paths that hold locks and cannot be left (`driver::BLOCK`, a
//! file system above it). So the asking core waits in place and lends itself to the driver's
//! thread until the answer is there (`proc::lend`). One request is under way at a time – the block
//! layer's lock allows no more. A driver that does not answer in [`ANSWER_MS`], ends or lets go of
//! its handle fails the request; the disk stays in the list without a driver and takes the next
//! process of the same device, so the numbers the rest of the kernel holds never move. One that did not answer
//! costs that time once: until it is back at its handle every further request fails at once. (The look for the
//! file systems of a new disk asks seven times. With one processor the computer stood for 70 s, in which nobody
//! reloads the hardware watchdog: it restarted. Gate PLATTEN-TREIBER in the CI, 25.12.2026.)
//!
//! What the process hands over is checked for its length only – it is the content of a disk,
//! which every reader above treats as foreign data anyway.

use super::super::{EAGAIN, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::driver::{BlockDev, Result, BLOCK};
use crate::proc;
use crate::syscall::with;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// Announce the disk; argument: user address of `[sectors: u64, sector size: u32, 0: u32]`.
/// Returns the disk's number in the block layer.
pub const UPCI_BLK_ATTACH: u64 = 0x5550_4310;
/// Fetch the request that waits; argument: user address of a [`WIRE`]-byte record whose last two
/// words name the process's buffer and its size. The kernel fills in id, operation, first sector
/// and sector count and, for a write, copies the data to the buffer. `-EAGAIN`: none waits.
pub const UPCI_BLK_NEXT: u64 = 0x5550_4311;
/// End of a request; argument: user address of `[id: u64, status: u64, buffer: u64]` (status 0:
/// done; the buffer holds what a read returned).
pub const UPCI_BLK_DONE: u64 = 0x5550_4312;
/// The medium was pulled (a stick, a card): the disk is gone for good, what is put in next is a new one
/// (OFFEN-PLAN 9.10d).
pub const UPCI_BLK_DETACH: u64 = 0x5550_432c;
/// Bit of the handle's `read` mask: a request waits.
pub const BLK_BIT: u64 = 1 << 61;

pub const OP_READ: u64 = 0;
pub const OP_WRITE: u64 = 1;
pub const OP_FLUSH: u64 = 2;
/// Bytes of the request record: id, operation, first sector, sectors, buffer, buffer size.
const WIRE: usize = 48;
/// Largest request (bytes); longer reads and writes go in pieces.
const MAX_BYTES: usize = 128 * 1024;
const SECTOR: usize = 512;
/// Time the driver has for one request.
const ANSWER_MS: u64 = 10_000;
/// Time a request waits for the driver that stands by to take the disk over (`proc/carried.rs`).
const REVIVE_MS: u64 = 5_000;
/// How long a failed request to a disk with a driver standing by waits for the holder to change.
const SETTLE_MS: u64 = 500;
const NO_ANSWER: &str = "treiberprozess antwortet nicht";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Idle,
    /// Waits for the driver to fetch it.
    Posted,
    /// The driver has it.
    Taken,
    Done,
    Failed,
}

struct Job {
    id: u64,
    stage: Stage,
    op: u64,
    lba: u64,
    /// What a write carries to the driver and a read brings back.
    data: Vec<u8>,
}

/// State shared by the disk (block layer) and the handle (driver process).
struct Shared {
    /// `bus << 8 | device << 3 | function` of the controller.
    addr: u16,
    name: String,
    sectors: u64,
    /// Slot of the handle that drives the disk, plus one; 0: nobody.
    holder: AtomicUsize,
    /// The driver's thread (the one that announced the disk).
    pid: AtomicU64,
    job: Mutex<Job>,
    /// Local APIC number of the core that waits for the answer, plus one; 0: none.
    waiter: AtomicU32,
    served: AtomicU64,
    failed: AtomicU64,
    /// Requests asked a second time because their driver ended under them.
    again: AtomicU64,
    /// Its number in the block layer (`driver::BLOCK` only grows, so the number stays).
    nr: usize,
    /// Behind a USB host or SD host controller: a drive the person can pull (written as such,
    /// `fs_rw::removable`).
    removable: bool,
    /// Its driver reported the medium pulled ([`UPCI_BLK_DETACH`]).
    gone: AtomicBool,
    /// A request ran out of time, and the driver has not come to its handle for the next one or with the answer since.
    stuck: AtomicBool,
}

static BRIDGES: Mutex<Vec<Arc<Shared>>> = Mutex::new(Vec::new());

/// Whether disk `nr` of the block layer is a driver process's disk behind a USB or SD host
/// controller (a stick, a card).
pub fn removable(nr: usize) -> bool {
    BRIDGES.lock().iter().any(|s| s.nr == nr && s.removable)
}

struct Platte(Arc<Shared>);

impl Platte {
    /// One request to the driver; for a read the answer is copied to `back`. A request whose
    /// driver ended under it is asked once more of the driver that took over (reads, writes and
    /// flushes can be repeated).
    fn ask(&self, op: u64, lba: u64, out: &[u8], mut back: Option<&mut [u8]>) -> Result<()> {
        let before = self.0.holder.load(Ordering::Acquire);
        let first = self.ask_once(op, lba, out, back.as_deref_mut());
        if first.is_ok() || before == 0 || proc::carried::own() {
            return first;
        }
        let Some(next) = proc::carried::successors(self.0.addr) else { return first };
        // A disk the kernel keeps a driver for: the request may have failed because its driver ended.
        // The disk loses its holder only when the handle of that process closes (`detach`), which
        // another core does a moment after the request has seen the process gone - and the process that
        // stood by may hold the disk already. So: asked once more as soon as the holder is another one
        // than the one this request went to; a driver that is still there after SETTLE_MS reported
        // the error itself.
        // Meanwhile this core runs the processes that may take over (their sleeps let interrupts in).
        let s = &self.0;
        // One that does not answer at all any more is ended: the system would stand on this disk for good.
        if s.stuck.load(Ordering::Acquire) {
            proc::carried::end_hung(s.pid.load(Ordering::Acquire));
        }
        let mut moved = || s.holder.load(Ordering::Acquire) != before;
        let end = crate::arch::uptime_ms() + SETTLE_MS;
        while !moved() && crate::arch::uptime_ms() <= end {
            for pid in next.into_iter().filter(|p| *p != 0) {
                if proc::lend::until(pid, SETTLE_MS / 10, &mut moved, &|| {}) {
                    break;
                }
            }
        }
        if !moved() {
            return first;
        }
        self.0.again.fetch_add(1, Ordering::Relaxed);
        self.ask_once(op, lba, out, back)
    }

    /// A request of the disk's own driver (a kernel path in its thread): the thread that would answer
    /// is this one. It failed after ANSWER_MS before and held the block layer that long; now at once,
    /// with what the thread was doing.
    fn asked_by_driver(&self, op: u64, lba: u64) -> bool {
        let s = &self.0;
        let me = proc::current();
        if me == 0 || me != s.pid.load(Ordering::Acquire) {
            return false;
        }
        crate::kprintln!(
            "[blockbruecke] {}: auftrag (op {op}, lba {lba}) aus dem treiber selbst: prozess {me}, kern {}, systemaufruf {:?}, rip {:#x}, geliehen {}",
            s.name,
            crate::percpu::id(),
            proc::lend::call(),
            crate::percpu::me().sys_rip,
            proc::lend::active()
        );
        s.failed.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// The log line of a request whose driver did not answer in time.
    fn unanswered(&self, id: u64, stage: Stage, holder: usize) {
        let s = &self.0;
        crate::kprintln!(
            "[blockbruecke] {}: auftrag {id} ohne antwort: stufe {stage:?}, halter {}, prozess {}, wartet-bit {}",
            s.name,
            s.holder.load(Ordering::Acquire),
            s.pid.load(Ordering::Acquire),
            PENDING[holder - 1].load(Ordering::Acquire) & BLK_BIT != 0
        );
    }

    /// The slot of the disk's driver, plus one; a disk without one whose kernel keeps a driver that
    /// stands by waits here until that one has taken it over (0: still none).
    fn holder_or_revive(&self) -> usize {
        let s = &self.0;
        let mut holder = s.holder.load(Ordering::Acquire);
        if holder == 0 && !proc::carried::own() {
            if let Some(next) = proc::carried::successors(s.addr) {
                // the kernel keeps a driver that stands by for this disk: it binds the device and
                // announces the disk with calls on its handle alone - run here until it has
                // (a process that is gone ends its turn at once)
                proc::carried::lost(s.addr);
                for pid in next.into_iter().filter(|p| *p != 0) {
                    if proc::lend::until(pid, REVIVE_MS, &mut || s.holder.load(Ordering::Acquire) != 0, &|| {}) {
                        break;
                    }
                }
                holder = s.holder.load(Ordering::Acquire);
            }
        }
        holder
    }

    /// Puts the request where the driver fetches it; its number. `want`: bytes a read brings back.
    fn post(&self, op: u64, lba: u64, out: &[u8], want: usize) -> Result<u64> {
        let mut j = self.0.job.lock();
        j.id += 1;
        (j.stage, j.op, j.lba) = (Stage::Posted, op, lba);
        j.data.clear();
        if j.data.try_reserve(out.len().max(want)).is_err() {
            j.stage = Stage::Idle;
            return Err("kein speicher".into());
        }
        j.data.extend_from_slice(out);
        j.data.resize(out.len().max(want), 0);
        Ok(j.id)
    }

    fn ask_once(&self, op: u64, lba: u64, out: &[u8], back: Option<&mut [u8]>) -> Result<()> {
        let s = &self.0;
        if s.gone.load(Ordering::Acquire) {
            return Err("datentraeger abgezogen".into());
        }
        // the disk's own driver asks (a kernel path in its thread): nobody can answer (OFFEN-PLAN 7.28)
        if self.asked_by_driver(op, lba) {
            return Err("treiberprozess fragt sich selbst".into());
        }
        let holder = self.holder_or_revive();
        if holder == 0 {
            return Err("kein treiberprozess".into());
        }
        if s.stuck.load(Ordering::Acquire) {
            s.failed.fetch_add(1, Ordering::Relaxed);
            return Err(NO_ANSWER.into());
        }
        let want = back.as_ref().map_or(0, |b| b.len());
        let id = self.post(op, lba, out, want)?;
        PENDING[holder - 1].fetch_or(BLK_BIT, Ordering::AcqRel);
        key(holder - 1).changed(crate::kernspeed::Src::Geraet);
        let ended = |s: &Shared| s.job.try_lock().is_some_and(|j| j.id != id || matches!(j.stage, Stage::Done | Stage::Failed));
        // (a sleep that ended without the driver: it looks at its device as if a request had come)
        let poke = || {
            PENDING[holder - 1].fetch_or(BLK_BIT, Ordering::AcqRel);
            key(holder - 1).changed(crate::kernspeed::Src::Geraet);
        };
        s.waiter.store(crate::apic::id() + 1, Ordering::Release);
        let answered = proc::lend::until(s.pid.load(Ordering::Acquire), ANSWER_MS, &mut || ended(s), &poke);
        s.waiter.store(0, Ordering::Release);
        let mut j = s.job.lock();
        let ok = answered && j.id == id && j.stage == Stage::Done && j.data.len() >= want;
        let stage = j.stage;
        j.stage = Stage::Idle;
        if !ok {
            if !answered {
                self.unanswered(id, stage, holder);
                s.stuck.store(true, Ordering::Release);
                // (it asks for a request once it is back, also if its answer came this very moment)
                poke();
            }
            s.failed.fetch_add(1, Ordering::Relaxed);
            return Err(if answered { "treiberprozess meldet einen fehler" } else { NO_ANSWER }.into());
        }
        if let Some(b) = back {
            b.copy_from_slice(&j.data[..want]);
        }
        s.served.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn range(&self, lba: u64, len: usize) -> Result<()> {
        let end = lba.checked_add((len / SECTOR) as u64);
        if !len.is_multiple_of(SECTOR) || end.is_none_or(|e| e > self.0.sectors) {
            return Err("ausserhalb des datentraegers".into());
        }
        Ok(())
    }
}

impl BlockDev for Platte {
    fn name(&self) -> String {
        self.0.name.clone()
    }
    fn sectors(&self) -> u64 {
        self.0.sectors
    }
    fn gone(&self) -> bool {
        self.0.gone.load(Ordering::Acquire)
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        self.range(lba, buf.len())?;
        for (i, piece) in buf.chunks_mut(MAX_BYTES).enumerate() {
            self.ask(OP_READ, lba + (i * MAX_BYTES / SECTOR) as u64, &[], Some(piece))?;
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        self.range(lba, buf.len())?;
        for (i, piece) in buf.chunks(MAX_BYTES).enumerate() {
            self.ask(OP_WRITE, lba + (i * MAX_BYTES / SECTOR) as u64, piece, None)?;
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        self.ask(OP_FLUSH, 0, &[], None)
    }
}

impl Shared {
    /// The answer is there (or will not come): a core that sleeps for it elsewhere looks now.
    fn wake_waiter(&self) {
        let w = self.waiter.load(Ordering::Acquire);
        if w != 0 && w - 1 != crate::apic::id() {
            crate::apic::without_interrupts(|| crate::apic::send_wake(w - 1));
        }
    }
}

/// Whether the disk of the controller at `addr` has a driver process right now.
pub fn attached(addr: u16) -> bool {
    BRIDGES.lock().iter().any(|s| s.addr == addr && s.holder.load(Ordering::Acquire) != 0)
}

/// Whether the running thread drives a disk behind a driver process, or stands by for one (it may
/// have bound the device a moment ago). A kernel path on such a thread must neither read a disk
/// nor wait for the locks of one: the request it waits for would be its own to serve.
pub fn on_driver() -> bool {
    let me = proc::current();
    me != 0 && (proc::carried::own() || BRIDGES.lock().iter().any(|s| s.holder.load(Ordering::Acquire) != 0 && s.pid.load(Ordering::Acquire) == me))
}

/// Whether the handle `b` drives a disk: its `read` then waits for requests even without an
/// interrupt of its own (a controller driven by polling, the IDE channels).
pub fn holds(b: &Bound) -> bool {
    of(b).is_some()
}

/// The disk the handle `b` drives.
fn of(b: &Bound) -> Option<Arc<Shared>> {
    BRIDGES.lock().iter().find(|s| s.holder.load(Ordering::Acquire) == b.slot + 1).cloned()
}

fn word(b: &[u8], i: usize) -> u64 {
    let mut w = [0u8; 8];
    w.copy_from_slice(&b[i * 8..i * 8 + 8]);
    u64::from_le_bytes(w)
}

fn attach(b: &Bound, arg: u64) -> i64 {
    // a mass-storage controller (class 01), a USB host controller (a stick or disk behind it) or an
    // SD host controller (08/05, the card in its slot): no other device becomes a disk of the block layer
    if b.dev.class != 0x01 && !matches!((b.dev.class, b.dev.subclass), (0x0c, 0x03) | (0x08, 0x05)) {
        return -EACCES;
    }
    // a process with threads cannot be run by the waiting processor (`proc::lend`)
    if with(|p| p.space().is_multi()).unwrap_or(true) {
        return -EACCES;
    }
    let Some(a) = with(|p| proc::read_user(p.space(), arg, 16)).flatten() else { return -EFAULT };
    let (sectors, size) = (word(&a, 0), word(&a, 1));
    if sectors == 0 || sectors > u64::MAX / SECTOR as u64 || size != SECTOR as u64 {
        return -EINVAL;
    }
    let addr = (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16;
    let mut list = BRIDGES.lock();
    let s = match list.iter().find(|s| s.addr == addr) {
        // the disk of this controller is known: the same disk, or none (its numbers are in use).
        // The block layer's lock is not taken: a request to this very disk may hold it while it
        // waits for this driver (the successor of one that ended under it)
        Some(s) if s.sectors != sectors => return -EINVAL,
        Some(s) => s.clone(),
        None => {
            // not waited for: its holder may be waiting for this very process (a request to another
            // disk of it) – the process tries again; nothing changed before
            let Some(mut bl) = BLOCK.try_lock() else { return -EAGAIN };
            let s = Arc::new(Shared {
                addr,
                name: alloc::format!("treiberprozess {}", b.dev.id()),
                removable: matches!((b.dev.class, b.dev.subclass), (0x0c, 0x03) | (0x08, 0x05)),
                sectors,
                holder: AtomicUsize::new(0),
                pid: AtomicU64::new(0),
                job: Mutex::new(Job { id: 0, stage: Stage::Idle, op: 0, lba: 0, data: Vec::new() }),
                waiter: AtomicU32::new(0),
                served: AtomicU64::new(0),
                failed: AtomicU64::new(0),
                again: AtomicU64::new(0),
                gone: AtomicBool::new(false),
                stuck: AtomicBool::new(false),
                nr: bl.len(),
            });
            bl.push(Box::new(Platte(s.clone())));
            list.push(s.clone());
            s
        }
    };
    drop(list);
    s.pid.store(proc::current(), Ordering::Release);
    s.stuck.store(false, Ordering::Release);
    s.holder.store(b.slot + 1, Ordering::Release);
    crate::kprintln!("[pci-griff] {} -> platte {}: {} MB (treiberprozess, blockbruecke)", b.dev.id(), s.name, (sectors * SECTOR as u64) >> 20);
    s.nr as i64
}

fn next(s: &Shared, arg: u64) -> i64 {
    let Some(rec) = with(|p| proc::read_user(p.space(), arg, WIRE)).flatten() else { return -EFAULT };
    let (buf, cap) = (word(&rec, 4), word(&rec, 5));
    let mut j = s.job.lock();
    if j.stage != Stage::Posted {
        return -EAGAIN;
    }
    let out: &[u8] = if j.op == OP_WRITE { &j.data } else { &[] };
    if (j.data.len() as u64) > cap {
        j.stage = Stage::Failed;
        return -EINVAL;
    }
    let mut head = [0u8; 32];
    for (i, w) in [j.id, j.op, j.lba, (j.data.len() / SECTOR) as u64].iter().enumerate() {
        head[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    let ok = with(|p| proc::write_user(p.space(), arg, &head) && (out.is_empty() || proc::write_user(p.space(), buf, out))).unwrap_or(false);
    if !ok {
        j.stage = Stage::Failed;
        return -EFAULT;
    }
    j.stage = Stage::Taken;
    1
}

fn done(s: &Shared, arg: u64) -> i64 {
    let Some(rec) = with(|p| proc::read_user(p.space(), arg, 24)).flatten() else { return -EFAULT };
    let (id, status, buf) = (word(&rec, 0), word(&rec, 1), word(&rec, 2));
    let mut j = s.job.lock();
    if j.id != id || j.stage != Stage::Taken {
        return -EINVAL;
    }
    if status != 0 {
        j.stage = Stage::Failed;
        return 0;
    }
    if j.op == OP_READ {
        let Some(data) = with(|p| proc::read_user(p.space(), buf, j.data.len())).flatten() else {
            j.stage = Stage::Failed;
            return -EFAULT;
        };
        j.data = data;
    }
    j.stage = Stage::Done;
    drop(j);
    s.wake_waiter();
    0
}

/// The medium of `s` was pulled: a request under way fails, the block layer keeps the disk's number without a
/// disk, and the next [`UPCI_BLK_ATTACH`] of this driver announces a new one. `fs_late` takes its file systems
/// away. Only a drive that can be pulled; the disk of a storage controller stays (`EPERM`).
fn pulled(s: &Arc<Shared>) -> i64 {
    if !s.removable {
        return -1;
    }
    BRIDGES.lock().retain(|o| !Arc::ptr_eq(o, s));
    s.gone.store(true, Ordering::Release);
    let mut j = s.job.lock();
    s.holder.store(0, Ordering::Release);
    if matches!(j.stage, Stage::Posted | Stage::Taken) {
        j.stage = Stage::Failed;
    }
    drop(j);
    s.wake_waiter();
    crate::driver::LEFT.fetch_add(1, Ordering::AcqRel);
    0
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_BLK_ATTACH {
        return Some(attach(b, arg));
    }
    if !matches!(req, UPCI_BLK_NEXT | UPCI_BLK_DONE | UPCI_BLK_DETACH) {
        return None;
    }
    let Some(s) = of(b) else { return Some(-ENODEV) };
    s.stuck.store(false, Ordering::Release);
    Some(match req {
        UPCI_BLK_NEXT => next(&s, arg),
        UPCI_BLK_DONE => done(&s, arg),
        _ => pulled(&s),
    })
}

/// The handle in `slot` is gone: its disk has no driver, a request under way fails.
pub fn detach(slot: usize) {
    for s in BRIDGES.lock().iter() {
        // The request is failed under the same lock the holder is given up under: a request that is
        // asked once more goes to the next holder only after this one is gone, and must not be the
        // one that is failed here (seen with two processors: the repeated request "failed" too).
        let mut j = s.job.lock();
        if s.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            if matches!(j.stage, Stage::Posted | Stage::Taken) {
                j.stage = Stage::Failed;
            }
            drop(j);
            s.wake_waiter();
            proc::carried::lost(s.addr);
        }
    }
}

/// Lines of `/proc/ultar/pci-griffe`: one per disk behind a driver process.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    let (loans, vain) = proc::lend::counts();
    for s in BRIDGES.lock().iter() {
        let state = match (s.holder.load(Ordering::Acquire), s.stuck.load(Ordering::Acquire)) {
            (0, _) => "ohne-treiber",
            (_, true) => "antwortet-nicht",
            (_, false) => "bedient",
        };
        let (again, pid) = (s.again.load(Ordering::Relaxed), s.pid.load(Ordering::Relaxed));
        let _ = writeln!(out, "platte {} {state} auftraege:{} fehler:{} leihen:{loans} vergeblich:{vain} wiederholt:{again} prozess:{pid}", s.name, s.served.load(Ordering::Relaxed), s.failed.load(Ordering::Relaxed));
    }
}

/// Console `platten probe <n>`: checks a disk behind a driver process through the block layer -
/// a read in several pieces, then the last sector written inverted, flushed, read back and put
/// back as it was. The disk holds afterwards what it held before. Returns the milliseconds it took.
pub fn probe(n: usize) -> Result<u64> {
    let start = crate::arch::uptime_ms();
    let mut bl = BLOCK.lock();
    let Some(d) = bl.get_mut(n).filter(|d| d.name().starts_with("treiberprozess ")) else {
        return Err("keine platte hinter einem treiberprozess".into());
    };
    let many = (d.sectors() as usize).min(3 * MAX_BYTES / SECTOR / 2);
    let (mut long, mut first) = (alloc::vec![0u8; many * SECTOR], alloc::vec![0u8; SECTOR]);
    d.read(0, &mut long)?;
    d.read(0, &mut first)?;
    let last = d.sectors() - 1;
    let (mut old, mut seen, mut again) = (alloc::vec![0u8; SECTOR], alloc::vec![0u8; SECTOR], alloc::vec![0u8; SECTOR]);
    d.read(last, &mut old)?;
    let new: Vec<u8> = old.iter().map(|b| !b).collect();
    d.write(last, &new)?;
    d.flush()?;
    d.read(last, &mut seen)?;
    d.write(last, &old)?;
    d.flush()?;
    d.read(last, &mut again)?;
    if long[..SECTOR] != first[..] || seen != new || again != old {
        return Err("gelesen ist nicht, was geschrieben wurde".into());
    }
    Ok(crate::arch::uptime_ms() - start)
}
