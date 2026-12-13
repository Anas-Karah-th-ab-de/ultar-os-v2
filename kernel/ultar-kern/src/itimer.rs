//! The real-time interval timer of a process (`ITIMER_REAL`: `alarm`, `setitimer`, `getitimer`).
//! At its expiry the process gets `SIGALRM`; with an interval the timer starts again. `ping`
//! sends every further echo request from its `SIGALRM` handler – without the timer it hung after
//! the first answer (OFFEN-PLAN 4.3j).
//!
//! One entry per thread group, beside the process table and bounded; the scheduler's wake pass
//! (`proc::run_one`, at most every millisecond, the tick wakes idle cores) fires what is due. Not
//! inherited by `fork`, kept over `execve`, gone when the group ends (as on Linux).
//! `ITIMER_VIRTUAL`/`ITIMER_PROF` (processor time) are not provided: `EINVAL`.

use crate::proc::Proc;
use crate::syscall::{get, put, with};
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Thread group, next expiry (uptime in µs), interval in µs (0: once).
static TIMERS: Mutex<Vec<(u64, u64, u64)>> = Mutex::new(Vec::new());
/// The earliest expiry in the table (`u64::MAX`: none): the wake pass looks at the table only then.
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
/// At most this many timers at once (one per thread group).
const MAX: usize = 4096;
const SIGALRM: u64 = 14;
const EINVAL: i64 = -22;
const EFAULT: i64 = -14;
const EAGAIN: i64 = -11;
const US: u64 = 1_000_000;

fn now_us() -> u64 {
    crate::arch::uptime_ns() / 1000
}

fn recompute(t: &[(u64, u64, u64)]) {
    NEXT.store(
        t.iter().map(|e| e.1).min().unwrap_or(u64::MAX),
        Ordering::Relaxed,
    );
}

/// Sets the timer of `tgid`: expiry after `value` µs (0: off), then every `interval` µs. Returns
/// the old (remaining, interval) in µs; `Err(EAGAIN)` when the table is full.
fn set(tgid: u64, value: u64, interval: u64) -> Result<(u64, u64), i64> {
    let now = now_us();
    let mut t = TIMERS.lock();
    let old = t.iter().position(|e| e.0 == tgid).map(|i| t.swap_remove(i));
    if value > 0 {
        if t.len() >= MAX {
            if let Some(o) = old {
                t.push(o);
            }
            return Err(EAGAIN);
        }
        crate::heap::kernel(|| t.push((tgid, now.saturating_add(value), interval)));
    }
    recompute(&t);
    Ok(old.map_or((0, 0), |o| (o.1.saturating_sub(now).max(1), o.2)))
}

/// The timer of `tgid` now: (remaining, interval) in µs.
fn current(tgid: u64) -> (u64, u64) {
    let now = now_us();
    TIMERS
        .lock()
        .iter()
        .find(|e| e.0 == tgid)
        .map_or((0, 0), |e| (e.1.saturating_sub(now).max(1), e.2))
}

/// The thread group `tgid` ended: its timer goes.
pub fn forget(tgid: u64) {
    if NEXT.load(Ordering::Relaxed) == u64::MAX {
        return;
    }
    let mut t = TIMERS.lock();
    t.retain(|e| e.0 != tgid);
    recompute(&t);
}

/// Fires the due timers (the caller holds the process table). A group that no longer exists loses
/// its timer.
pub fn fire(ps: &mut Vec<Box<Proc>>) {
    let now = now_us();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    let mut due: Vec<u64> = Vec::new();
    {
        let mut t = TIMERS.lock();
        for e in t.iter_mut().filter(|e| e.1 <= now) {
            due.push(e.0);
            // an interval starts again from the expiry; one that fell far behind, from now
            e.1 = if e.2 == 0 {
                0
            } else if e.1 + e.2 > now {
                e.1 + e.2
            } else {
                now + e.2
            };
        }
        t.retain(|e| e.1 != 0);
        recompute(&t);
    }
    // without the timer table held: the signal may end the group, which forgets its timer
    for tgid in due {
        if !crate::signal::send_locked(ps, tgid, 0, SIGALRM) {
            forget(tgid);
        }
    }
}

/// `struct timeval` → µs (`None`: out of range).
fn timeval_us(b: &[u8]) -> Option<u64> {
    let sec = i64::from_le_bytes(b.get(0..8)?.try_into().ok()?);
    let usec = i64::from_le_bytes(b.get(8..16)?.try_into().ok()?);
    if sec < 0 || !(0..US as i64).contains(&usec) {
        return None;
    }
    (sec as u64).checked_mul(US)?.checked_add(usec as u64)
}

fn timeval_bytes(us: u64, out: &mut Vec<u8>) {
    out.extend_from_slice(&((us / US) as i64).to_le_bytes());
    out.extend_from_slice(&((us % US) as i64).to_le_bytes());
}

/// `struct itimerval` (interval, then value) of (remaining, interval) to user memory at `va`.
fn put_itimerval(va: u64, (value, interval): (u64, u64)) -> bool {
    let mut b = Vec::with_capacity(32);
    timeval_bytes(interval, &mut b);
    timeval_bytes(value, &mut b);
    put(va, &b)
}

fn me() -> u64 {
    with(|p| p.tgid).unwrap_or(0)
}

/// `alarm(seconds)`: the seconds the old timer had left (rounded like Linux), 0 if none.
pub fn sys_alarm(secs: u64) -> i64 {
    let value = secs.min(u32::MAX as u64) * US;
    match set(me(), value, 0) {
        Ok((rem, _)) if rem > 0 => (rem / US + u64::from(rem % US >= US / 2 || rem < US)) as i64,
        Ok(_) => 0,
        Err(_) => 0,
    }
}

/// `setitimer(which, new, old)`.
pub fn sys_setitimer(which: u64, new: u64, old: u64) -> i64 {
    if which != 0 {
        return EINVAL;
    }
    // no new value: the timer stops (as Linux, which warns about it)
    let (interval, value) = if new == 0 {
        (0, 0)
    } else {
        let Some(b) = get(new, 32) else { return EFAULT };
        match (timeval_us(&b[0..16]), timeval_us(&b[16..32])) {
            (Some(i), Some(v)) => (i, v),
            _ => return EINVAL,
        }
    };
    match set(me(), value, interval) {
        Ok(o) if old == 0 || put_itimerval(old, o) => 0,
        Ok(_) => EFAULT,
        Err(e) => e,
    }
}

/// `getitimer(which, cur)`.
pub fn sys_getitimer(which: u64, cur: u64) -> i64 {
    if which != 0 {
        return EINVAL;
    }
    if put_itimerval(cur, current(me())) {
        0
    } else {
        EFAULT
    }
}
