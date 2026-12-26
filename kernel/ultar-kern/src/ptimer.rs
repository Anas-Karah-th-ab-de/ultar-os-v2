//! The timers a program makes itself (POSIX: `timer_create`, `timer_settime`, `timer_gettime`, `timer_getoverrun`,
//! `timer_delete`): each has its clock, its interval and the signal it sends to the process or to one of its threads, with
//! the word the program gave it (`SIGEV_THREAD` of the C library rests on that). `timeout` of today's Ubuntu ended at once
//! without them, with 125 and not a word, and started nothing (26.12.2026).
//!
//! One bounded table beside the process table. [`crate::itimer::fire`] looks at it, at most every millisecond. A signal
//! waits as one bit of its thread, so what else came before it was taken is counted (the overrun), and which timer sent
//! it is looked up when it is taken ([`taken`]). Not inherited by `fork`, gone with `execve` and with the process, as on
//! Linux. Timers of processor time (`CLOCK_PROCESS_CPUTIME_ID`, `CLOCK_THREAD_CPUTIME_ID`) are not provided: `EINVAL`.

use crate::proc::{Procs, State, PROCS};
use crate::syscall::{get, put, with};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

const EAGAIN: i64 = -11;
const EFAULT: i64 = -14;
const EINVAL: i64 = -22;
const SIGALRM: u64 = 14;
const NS: u64 = 1_000_000_000;
/// `si_code` of a signal that a timer sent.
const SI_TIMER: i32 = -2;
/// At most this many timers of one process, and of all.
const OF_ONE: usize = 128;
const OF_ALL: usize = 8192;

struct Timer {
    tgid: u64,
    id: u64,
    /// A moment given for it is one of the wall clock.
    wall: bool,
    /// The signal it sends (0: none, the program looks itself), the thread it goes to (0: the process), the program's word.
    sig: u64,
    tid: u64,
    word: u64,
    /// The next expiry (uptime in ns; 0: off), then again after so long (0: once).
    next: u64,
    every: u64,
    /// Its signal went out and was not taken yet; how often it expired since; how often until the last one was taken.
    sent: bool,
    missed: u64,
    last: u64,
}

static TIMERS: Mutex<Vec<Timer>> = Mutex::new(Vec::new());
/// The earliest expiry in the table (`u64::MAX`: none), and how many timers there are: nobody else looks at the table.
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
static COUNT: AtomicUsize = AtomicUsize::new(0);

fn recompute(t: &[Timer]) {
    NEXT.store(t.iter().map(|e| e.next).filter(|n| *n != 0).min().unwrap_or(u64::MAX), Ordering::Relaxed);
    COUNT.store(t.len(), Ordering::Relaxed);
}

/// `f` on the timer `id` of the calling process.
fn change<R>(id: u64, f: impl FnOnce(&mut Timer) -> R) -> Result<R, i64> {
    let me = with(|p| p.tgid).unwrap_or(0);
    let mut t = TIMERS.lock();
    let done = t.iter_mut().find(|e| e.tgid == me && e.id == id).map(f).ok_or(EINVAL);
    recompute(&t);
    done
}

/// The thread the calling process names as `tid`, if it is one of its own.
fn own_thread(tid: i32) -> Option<u64> {
    let local = u64::try_from(tid).ok()?;
    let (pid, me) = with(|p| p.link.ns().global(local).map(|pid| (pid, p.tgid)))??;
    let ps = PROCS.lock();
    ps.iter().any(|p| p.pid == pid && p.tgid == me && !matches!(p.state, State::Zombie(_) | State::Dead)).then_some(pid)
}

/// What the `sigevent` at `at` asks for: the program's word (`None`: the timer's number), the signal, the thread.
fn wanted(at: u64) -> Result<(Option<u64>, u64, u64), i64> {
    const SIGNAL: i32 = 0;
    const NONE: i32 = 1;
    const THREAD: i32 = 2;
    const THREAD_ID: i32 = 4;
    if at == 0 {
        return Ok((None, SIGALRM, 0));
    }
    let b = get(at, 20).ok_or(EFAULT)?;
    let int = |i: usize| b.get(i..i + 4).and_then(|x| x.try_into().ok()).map_or(0, i32::from_le_bytes);
    let (word, sig, how) = (crate::le::u64_at(&b, 0), int(8), int(12));
    match how {
        NONE => Ok((word, 0, 0)),
        SIGNAL | THREAD | THREAD_ID if !(1..=64).contains(&sig) => Err(EINVAL),
        SIGNAL | THREAD => Ok((word, sig as u64, 0)),
        THREAD_ID => own_thread(int(16)).map(|t| (word, sig as u64, t)).ok_or(EINVAL),
        _ => Err(EINVAL),
    }
}

/// `timer_create(clock, event, id)`.
pub fn sys_create(clock: u64, event: u64, at: u64) -> i64 {
    let wall = match clock {
        0 => true,
        1 | 7 => false, // CLOCK_MONOTONIC, CLOCK_BOOTTIME
        _ => return EINVAL,
    };
    let (word, sig, tid) = match wanted(event) {
        Ok(w) => w,
        Err(e) => return e,
    };
    let me = with(|p| p.tgid).unwrap_or(0);
    let mut t = TIMERS.lock();
    let taken = |n: u64| t.iter().any(|e| e.tgid == me && e.id == n);
    let Some(id) = (0..OF_ONE as u64).find(|n| !taken(*n)).filter(|_| t.len() < OF_ALL) else { return EAGAIN };
    let new = Timer { tgid: me, id, wall, sig, tid, word: word.unwrap_or(id), next: 0, every: 0, sent: false, missed: 0, last: 0 };
    crate::heap::kernel(|| t.push(new));
    recompute(&t);
    drop(t);
    if put(at, &(id as i32).to_le_bytes()) {
        return 0;
    }
    sys_delete(id);
    EFAULT
}

/// `timer_settime(id, flags, new, old)`.
pub fn sys_settime(id: u64, flags: u64, new: u64, old: u64) -> i64 {
    let Some(b) = get(new, 32) else { return EFAULT };
    let (Some(every), Some(value)) = (span(&b, 0), span(&b, 16)) else { return EINVAL };
    let now = crate::arch::uptime_ns();
    let before = change(id, |t| {
        let before = left(t, now);
        let start = if t.wall { crate::syscall::wall_ns().saturating_sub(now) } else { 0 };
        (t.next, t.every) = match value {
            0 => (0, 0),
            // (a moment that is over: at once)
            v if flags & 1 != 0 => (v.saturating_sub(start).max(1), every),
            v => (now.saturating_add(v), every),
        };
        before
    });
    match before {
        Ok(b) if old == 0 || put(old, &told(b)) => 0,
        Ok(_) => EFAULT,
        Err(e) => e,
    }
}

/// `timer_gettime(id, now)`.
pub fn sys_gettime(id: u64, at: u64) -> i64 {
    match change(id, |t| left(t, crate::arch::uptime_ns())) {
        Ok(b) if put(at, &told(b)) => 0,
        Ok(_) => EFAULT,
        Err(e) => e,
    }
}

/// `timer_getoverrun(id)`: how often it expired beyond the signal taken last.
pub fn sys_getoverrun(id: u64) -> i64 {
    change(id, |t| t.last.min(i32::MAX as u64) as i64).unwrap_or_else(|e| e)
}

/// `timer_delete(id)`.
pub fn sys_delete(id: u64) -> i64 {
    let me = with(|p| p.tgid).unwrap_or(0);
    let mut t = TIMERS.lock();
    let Some(i) = t.iter().position(|e| e.tgid == me && e.id == id) else { return EINVAL };
    t.swap_remove(i);
    recompute(&t);
    0
}

/// The process `tgid` ended or became another program: its timers go.
pub fn forget(tgid: u64) {
    if COUNT.load(Ordering::Relaxed) != 0 {
        let mut t = TIMERS.lock();
        t.retain(|e| e.tgid != tgid);
        recompute(&t);
    }
}

/// Fires what is due (the caller holds the process table).
pub fn fire(ps: &mut Procs) {
    let now = crate::arch::uptime_ns();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    let mut due: Vec<(u64, u64, u64)> = Vec::new();
    {
        let mut t = TIMERS.lock();
        for e in t.iter_mut().filter(|e| e.next != 0 && e.next <= now) {
            let times = (now - e.next).checked_div(e.every).unwrap_or(0) + 1;
            e.next = if e.every == 0 { 0 } else { e.next + times * e.every };
            if e.sig == 0 {
                continue;
            }
            // (one that nobody took and that waits nowhere was ignored: the next goes out)
            let waits = |p: &crate::proc::Proc| p.tgid == e.tgid && p.pending & 1 << (e.sig - 1) != 0;
            if e.sent && ps.iter().any(|p| waits(p)) {
                e.missed += times;
            } else {
                (e.sent, e.missed) = (true, times - 1);
                due.push((e.tgid, e.tid, e.sig));
            }
        }
        recompute(&t);
    }
    // without the table held: the signal may end the process, which forgets its timers
    for (tgid, tid, sig) in due {
        crate::signal::send_locked(ps, tgid, tid, sig);
    }
}

/// What the signal of a timer carries.
pub struct Sent {
    id: u64,
    missed: u64,
    word: u64,
    /// The same signal of another timer waits behind it.
    pub more: bool,
}

/// The thread `tid` of the process `tgid` takes the signal `sig`: the timer that sent it, if one did.
pub fn taken(tgid: u64, tid: u64, sig: u64) -> Option<Sent> {
    if COUNT.load(Ordering::Relaxed) == 0 {
        return None;
    }
    let mut t = TIMERS.lock();
    let mut of = t.iter_mut().filter(|e| e.tgid == tgid && e.sig == sig && e.sent && (e.tid == 0 || e.tid == tid));
    let e = of.next()?;
    (e.sent, e.last) = (false, e.missed);
    Some(Sent { id: e.id, missed: e.missed, word: e.word, more: of.next().is_some() })
}

impl Sent {
    /// Into a `siginfo` that names the signal already.
    pub fn fill_siginfo(&self, b: &mut [u8]) {
        let missed = self.missed.min(i32::MAX as u64) as i32;
        for (at, v) in [(8, SI_TIMER), (16, self.id as i32), (20, missed)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[24..32].copy_from_slice(&self.word.to_le_bytes());
    }

    /// Into a `signalfd_siginfo` that names the signal already.
    pub fn fill_signalfd(&self, b: &mut [u8]) {
        let missed = self.missed.min(i32::MAX as u64) as i32;
        for (at, v) in [(8, SI_TIMER), (24, self.id as i32), (32, missed), (44, self.word as i32)] {
            b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        b[48..56].copy_from_slice(&self.word.to_le_bytes());
    }
}

/// How long until the next expiry (0: off), and the interval.
fn left(t: &Timer, now: u64) -> (u64, u64) {
    (if t.next == 0 { 0 } else { t.next.saturating_sub(now).max(1) }, t.every)
}

/// The `timespec` at `at` of `b` in ns (`None`: none).
fn span(b: &[u8], at: usize) -> Option<u64> {
    let (sec, ns) = (crate::le::u64_at(b, at)?, crate::le::u64_at(b, at + 8)?);
    (sec <= i64::MAX as u64 && ns < NS).then(|| sec.saturating_mul(NS).saturating_add(ns))
}

/// The `itimerspec` (interval, then value) of [`left`].
fn told((value, every): (u64, u64)) -> Vec<u8> {
    [every / NS, every % NS, value / NS, value % NS].iter().flat_map(|w| w.to_le_bytes()).collect()
}
