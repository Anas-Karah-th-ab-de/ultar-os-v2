//! `futex`: a thread waits as long as a word of its memory holds a value, and is woken by the word's address. The waiting
//! is the scheduler's (`Wait::Futex`, `proc.rs`), what an address means `paging/cow.rs` says. Locks that lend their
//! holder the waiter's priority are not there (`ENOSYS`: the C library then refuses to make one).

use super::{futexop, get, now_ns, with, Res, EAGAIN, EFAULT, EINVAL, ENOSYS};
use crate::paging::FutexKey;
use crate::proc::{self, Wait, PROCS};
use core::sync::atomic::AtomicU32;

/// In the operation: the time is one of the wall clock.
const WALL_CLOCK: u64 = 256;
/// Whoever waits, whatever it waits for.
const ALL: u32 = u32::MAX;

/// `a`: word, operation, value, time or a second number, second word, last value.
pub(super) fn sys_futex(a: [u64; 6]) -> Res {
    let (at, value, last) = (a[0], a[2] as u32, a[5] as u32);
    // (as Linux; a word across the end of its page would be read from the frame behind it, whoever has that)
    if at & 3 != 0 {
        return Res::Val(-EINVAL);
    }
    let Some((key, pa)) = with(|p| p.space().futex(at)).flatten() else {
        return Res::Val(-EFAULT);
    };
    let clock = if a[1] & WALL_CLOCK != 0 { 0 } else { 1 };
    let done = match a[1] & 0x7f {
        0 => return wait((key, pa), value, deadline(a[3], None), ALL),
        9 => return wait((key, pa), value, deadline(a[3], Some(clock)), last),
        1 => wake(key, value, ALL),
        10 => wake(key, value, last),
        3 => requeue(key, value, a[3] as u32, a[4]),
        4 if word(pa) != last => Err(-EAGAIN),
        4 => requeue(key, value, a[3] as u32, a[4]),
        5 => wake_op(key, value, a[3] as u32, (a[4], last)),
        _ => Err(-ENOSYS),
    };
    Res::Val(done.map_or_else(|e| e, |n| n as i64))
}

fn word(pa: u64) -> u32 {
    // SAFETY: `pa` is the caller's own mapped page (`AddrSpace::futex`) and stays while this call holds the space's mark
    // (paging/mark.rs); the word in it is aligned.
    unsafe { core::ptr::read_volatile(pa as *const u32) }
}

/// Waits while the word at `pa` holds `value`, for a wake that names one of the bits of `mask`.
fn wait((key, pa): (FutexKey, u64), value: u32, until: Result<u64, i64>, mask: u32) -> Res {
    if mask == 0 {
        return Res::Val(-EINVAL);
    }
    let until = match until {
        Ok(t) => t,
        Err(e) => return Res::Val(e),
    };
    // before the look at the word (`proc::switch_out`)
    let seen = proc::futex_wakes(key);
    if word(pa) != value {
        return Res::Val(-EAGAIN);
    }
    Res::BlockWith(Wait::Futex(key, until, seen, mask), 0)
}

/// When a wait with the time at `time` ends, in ms since the start and never early; 0: never. With a `clock` the time
/// is a moment of that clock, else a length.
fn deadline(time: u64, clock: Option<u64>) -> Result<u64, i64> {
    if time == 0 {
        return Ok(0);
    }
    let b = get(time, 16).ok_or(-EFAULT)?;
    let (s, ns) = (
        crate::le::u64_at(&b, 0).unwrap_or(0),
        crate::le::u64_at(&b, 8).unwrap_or(0),
    );
    if s > i64::MAX as u64 || ns >= 1_000_000_000 {
        return Err(-EINVAL);
    }
    let t = s.saturating_mul(1_000_000_000).saturating_add(ns);
    let left = clock.map_or(t, |c| t.saturating_sub(now_ns(c)));
    Ok(now_ns(1).saturating_add(left).div_ceil(1_000_000).max(1))
}

/// (a call for nobody still wakes one, as Linux does)
fn wake(key: FutexKey, n: u32, mask: u32) -> Result<u64, i64> {
    if mask == 0 {
        return Err(-EINVAL);
    }
    Ok(proc::futex_wake_for(
        &mut PROCS.lock(),
        key,
        u64::from(n.max(1)),
        mask,
    ))
}

/// `FUTEX_REQUEUE`: up to `n` who wait on `key` wake, up to `more` of the others wait on the word at `at` from now on. A
/// condition told to all hands its threads to the lock this way, one after the other. How many woke or moved.
fn requeue(key: FutexKey, n: u32, more: u32, at: u64) -> Result<u64, i64> {
    if at & 3 != 0 || n > i32::MAX as u32 || more > i32::MAX as u32 {
        return Err(-EINVAL);
    }
    let (to, _) = with(|p| p.space().futex(at)).flatten().ok_or(-EFAULT)?;
    Ok(proc::futex_requeue(
        &mut PROCS.lock(),
        key,
        u64::from(n),
        (to, u64::from(more)),
    ))
}

/// `FUTEX_WAKE_OP` (`futexop.rs`): the word at `at` is changed as `op` says; up to `n` who wait on `key` wake, and up to
/// `most` who wait on that word if what it held asks for it. How many woke.
fn wake_op(key: FutexKey, n: u32, most: u32, (at, op): (u64, u32)) -> Result<u64, i64> {
    if at & 3 != 0 {
        return Err(-EINVAL);
    }
    let op = futexop::Op::read(op).ok_or(-ENOSYS)?;
    // (its own page first, as before every write; then the key of what is there)
    let there = with(|p| {
        p.space()
            .writable_page(at)
            .and_then(|_| p.space().futex(at))
    })
    .flatten();
    let (other, pa) = there.ok_or(-EFAULT)?;
    // SAFETY: `pa` is the caller's own page for writing, the word in it is aligned, and nobody else changes the address
    // space while this call holds its mark (paging/mark.rs). Programs change the word with atomic instructions too.
    let word = unsafe { AtomicU32::from_ptr(pa as *mut u32) };
    let mut ps = PROCS.lock();
    let held = op.change(word);
    let woken = proc::futex_wake_for(&mut ps, key, u64::from(n.max(1)), ALL);
    let there = if op.wakes(held) {
        proc::futex_wake_for(&mut ps, other, u64::from(most.max(1)), ALL)
    } else {
        0
    };
    Ok(woken + there)
}
