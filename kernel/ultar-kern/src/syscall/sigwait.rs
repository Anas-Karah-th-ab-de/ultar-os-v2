//! `rt_sigtimedwait` (`sigwait`, `sigwaitinfo`, `sigtimedwait`): a thread takes the signals it blocks itself, no handler
//! runs. Runtimes keep a thread for it; ART, the runtime of Android apps, ended at its start without it (3.1).

use super::*;

/// `SIGKILL` and `SIGSTOP`: nobody waits for them.
const NEVER: u64 = 1 << 8 | 1 << 18;

/// Takes the first signal of the set at `set` that waits for the calling process and names it in `info` (if given); its
/// number is the result. None there: waits for one, at most as long as the `timespec` at `limit` says (a null pointer:
/// for good), then `EAGAIN`. A handler that runs for another signal ends the wait (`signal::NEVER_AGAIN`).
pub(super) fn sys_sigtimedwait(set: u64, info: u64, limit: u64, size: u64) -> Res {
    if size != 8 {
        return Res::Val(-EINVAL);
    }
    let Some(set) = get(set, 8).and_then(|b| crate::le::u64_at(&b, 0)) else { return Res::Val(-EFAULT) };
    let ms = match time(limit) {
        Ok(ms) => ms,
        Err(e) => return Res::Val(e),
    };
    // (a signal taken that could not be named would be lost)
    if info != 0 && !ready_for(&[(info, 128)], 128) {
        return Res::Val(-EFAULT);
    }
    // read before the look: a signal sent right after it still ends the wait
    let seen = crate::waitkey::Key::signals(proc::current_group()).seen();
    let (sig, timer) = take_signal(set & !NEVER);
    if sig == 0 {
        return match poll_wait(ms, 0, seen) {
            Res::Val(_) => Res::Val(-EAGAIN),
            wait => wait,
        };
    }
    poll_done();
    if info != 0 {
        let mut b = vec![0u8; 128];
        b[0..4].copy_from_slice(&(sig as u32).to_le_bytes());
        timer.iter().for_each(|t| t.fill_siginfo(&mut b));
        if let Some(kid) = told_child(sig) {
            kid.siginfo(&mut b);
        }
        put(info, &b);
    }
    Res::Val(sig as i64)
}

/// The `timespec` at `at` in milliseconds, rounded up; -1: none given.
fn time(at: u64) -> Result<i64, i64> {
    if at == 0 {
        return Ok(-1);
    }
    let b = get(at, 16).ok_or(-EFAULT)?;
    let (sec, ns) = (crate::le::u64_at(&b, 0).unwrap_or(0), crate::le::u64_at(&b, 8).unwrap_or(0));
    if sec > i64::MAX as u64 || ns > 999_999_999 {
        return Err(-EINVAL);
    }
    Ok(timespec_ms_up(&b) as i64)
}
