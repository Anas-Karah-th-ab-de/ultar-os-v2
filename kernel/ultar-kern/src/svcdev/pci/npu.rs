//! NPU bridge of a device handle (OFFEN-PLAN 7.24 e, ADR `adr-treiber-benutzermodus`): the Intel
//! NPU's driver runs as a process (`ultar-npu-treiber`, the logic of `ultar_intel_npu` as in the
//! kernel driver), `/dev/accel/accel0` stays in the kernel (`svcdev/accel.rs`) with every check of
//! the requests, the programs' buffers and their pages. What only the NPU can answer – a context,
//! a mapping in its MMU, a job, its status, a reset – the kernel puts in a queue; the process
//! fetches it (`UPCI_NPU_NEXT`), carries it out and answers (`UPCI_NPU_DONE`). Bit 57 of the
//! handle's `read` mask: a request waits.
//!
//! A program's pages enter the NPU's IOMMU domain here, never in the process: the kernel maps them
//! into the domain of the device the process holds and hands over only their device addresses;
//! a driver process cannot reach pages nobody gave the NPU. The caller waits in place and lends its
//! core to the driver's thread (`proc::lend`, as the block and WLAN bridges); a driver that does
//! not answer in time or ends fails the request (`ENODEV` for the program).

use super::super::{EAGAIN, EFAULT, EINVAL, ENODEV};
use super::{key, Bound, EACCES, PENDING};
use crate::iommu::DmaDev;
use crate::proc;
use crate::syscall::with;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;
use ultar_intel_npu::wire::{self, Answer, Request, MAX_RECORD};

/// Announce the NPU (no argument): `/dev/accel/accel0` is served through this handle.
pub const UPCI_NPU_ATTACH: u64 = 0x5550_4329;
/// Fetch the request that waits; argument: user address of `{buffer: u64, capacity: u64}`. Returns
/// its length, `-EAGAIN` while none waits, `-EINVAL` if it does not fit (it stays).
pub const UPCI_NPU_NEXT: u64 = 0x5550_432a;
/// The answer to a request; argument: user address of `{buffer: u64, length: u64}`.
pub const UPCI_NPU_DONE: u64 = 0x5550_432b;
/// Bit of the `read` mask: a request waits.
pub const NPU_BIT: u64 = 1 << 57;

/// Answers kept for callers (more: the process answers what nobody asked).
const ANSWERS: usize = 64;
/// How long an ordinary request waits for its answer.
const ANSWER_MS: u64 = 3000;
/// Starting the firmware (facts, first context, a job after power-down) waits longer.
const LONG_MS: u64 = 15_000;

struct Shared {
    /// Slot of the handle that drives the NPU, plus one; 0: nobody.
    holder: AtomicUsize,
    /// Process of that handle (for `proc::lend`).
    pid: AtomicU64,
    /// The NPU's IOMMU domain (the device the handle holds).
    dma: DmaDev,
    next_id: AtomicU32,
    requests: Mutex<VecDeque<Vec<u8>>>,
    answers: Mutex<BTreeMap<u32, Answer>>,
    /// Requests that ran out of time or found no driver.
    failed: AtomicU64,
}

static BRIDGE: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

fn shared() -> Option<Arc<Shared>> {
    BRIDGE.lock().clone().filter(|s| s.holder.load(Ordering::Acquire) != 0)
}

/// Whether a driver process drives an NPU.
pub fn present() -> bool {
    shared().is_some()
}

/// The NPU's IOMMU domain while a process drives it.
pub fn dma() -> Option<DmaDev> {
    shared().map(|s| s.dma)
}

/// Asks the driver process and waits for its answer; `None`: no driver, no answer in time.
pub fn call(req: &Request) -> Option<Answer> {
    let s = shared()?;
    let ms = if matches!(req, Request::Facts | Request::Open | Request::Submit { .. } | Request::Heartbeat) { LONG_MS } else { ANSWER_MS };
    let id = s.next_id.fetch_add(1, Ordering::Relaxed);
    s.requests.lock().push_back(wire::encode_request(id, req));
    let holder = s.holder.load(Ordering::Acquire);
    let poke = || {
        if holder != 0 {
            PENDING[holder - 1].fetch_or(NPU_BIT, Ordering::AcqRel);
            key(holder - 1).changed(crate::kernspeed::Src::Geraet);
        }
    };
    poke();
    let pid = s.pid.load(Ordering::Acquire);
    let end = crate::arch::uptime_ms() + ms;
    let over = || s.answers.lock().contains_key(&id) || s.holder.load(Ordering::Acquire) != holder;
    let mut answered = false;
    while !answered && crate::arch::uptime_ms() < end {
        answered = proc::lend::until(pid, 5, &mut || over(), &poke) || over();
        if !answered {
            crate::arch::sleep_us(200);
        }
    }
    let a = s.answers.lock().remove(&id);
    if a.is_none() {
        // not answered: the request must not be carried out later
        s.requests.lock().retain(|r| r.get(..4) != Some(&id.to_le_bytes()[..]));
        s.failed.fetch_add(1, Ordering::Relaxed);
        let why = if answered { "npu driver gone" } else { "npu driver did not answer" };
        crate::kprintln!("[npu-bruecke] auftrag {id}: {why}");
    }
    a
}

fn attach(b: &Bound) -> i64 {
    // only a processing accelerator (class 12) is an NPU
    if b.dev.class != 0x12 {
        return -EACCES;
    }
    let s = Arc::new(Shared {
        holder: AtomicUsize::new(b.slot + 1),
        pid: AtomicU64::new(proc::current()),
        dma: b.dma(),
        next_id: AtomicU32::new(1),
        requests: Mutex::new(VecDeque::new()),
        answers: Mutex::new(BTreeMap::new()),
        failed: AtomicU64::new(0),
    });
    *BRIDGE.lock() = Some(s);
    crate::kprintln!("[pci-griff] {} -> accel/accel0: npu ueber die npu-bruecke", b.dev.id());
    0
}

/// `(buffer, length)` from the user's descriptor at `arg`.
fn descriptor(arg: u64) -> Option<(u64, usize)> {
    let d = with(|p| proc::read_user(p.space(), arg, 16)).flatten()?;
    let buf = u64::from_le_bytes(d[..8].try_into().ok()?);
    let len = usize::try_from(u64::from_le_bytes(d[8..].try_into().ok()?)).ok()?;
    Some((buf, len))
}

fn next(s: &Shared, arg: u64) -> i64 {
    let Some((buf, cap)) = descriptor(arg) else { return -EFAULT };
    let mut q = s.requests.lock();
    let Some(len) = q.front().map(|r| r.len()) else { return -EAGAIN };
    if cap < len {
        return -EINVAL;
    }
    let r = q.pop_front().unwrap_or_default();
    drop(q);
    if with(|p| proc::write_user(p.space(), buf, &r)).unwrap_or(false) {
        len as i64
    } else {
        -EFAULT
    }
}

fn done(s: &Shared, arg: u64) -> i64 {
    let Some((buf, len)) = descriptor(arg) else { return -EFAULT };
    if !(5..=MAX_RECORD).contains(&len) {
        return -EINVAL;
    }
    let Some(b) = with(|p| proc::read_user(p.space(), buf, len)).flatten() else { return -EFAULT };
    let Some((id, a)) = wire::decode_answer(&b) else { return -EINVAL };
    // only an answer somebody may wait for (ids are handed out in order)
    if id == 0 || id >= s.next_id.load(Ordering::Relaxed) {
        return -EINVAL;
    }
    let mut answers = s.answers.lock();
    if answers.len() >= ANSWERS {
        return -EAGAIN;
    }
    answers.insert(id, a);
    0
}

/// Whether the handle `b` serves the NPU bridge (it may wait in `read` for requests without
/// interrupts of its own).
pub fn holds(b: &Bound) -> bool {
    holds_slot(b.slot)
}

/// Whether the handle in `slot` drives the NPU.
pub(super) fn holds_slot(slot: usize) -> bool {
    BRIDGE.lock().as_ref().is_some_and(|s| s.holder.load(Ordering::Acquire) == slot + 1)
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    if req == UPCI_NPU_ATTACH {
        return Some(attach(b));
    }
    if !matches!(req, UPCI_NPU_NEXT | UPCI_NPU_DONE) {
        return None;
    }
    let Some(s) = BRIDGE.lock().clone().filter(|s| s.holder.load(Ordering::Acquire) == b.slot + 1) else { return Some(-ENODEV) };
    Some(match req {
        UPCI_NPU_NEXT => next(&s, arg),
        _ => done(&s, arg),
    })
}

/// The handle in `slot` is gone: the NPU is away until the next process announces it. Programs'
/// pages stay in the domain until their buffers end (`accel.rs`); the handle's end reset the NPU.
pub fn detach(slot: usize) {
    let g = BRIDGE.lock();
    let Some(s) = g.as_ref() else { return };
    if s.holder.compare_exchange(slot + 1, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        s.requests.lock().clear();
    }
}

/// Line of `/proc/ultar/pci-griffe` for the bridge.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    if let Some(s) = BRIDGE.lock().as_ref() {
        let state = if s.holder.load(Ordering::Acquire) == 0 { "ohne-treiber" } else { "aktiv" };
        let _ = writeln!(out, "npu accel0 {state} auftraege-wartend:{} gescheitert:{}", s.requests.lock().len(), s.failed.load(Ordering::Relaxed));
    }
}
