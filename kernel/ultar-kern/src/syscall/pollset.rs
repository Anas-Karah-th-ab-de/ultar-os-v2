//! `poll`, `ppoll`, `select`, `pselect6`: which descriptors of a list are ready, or wait until one is.
//!
//! As on Linux the list may name as many descriptors as the process may have (`RLIMIT_NOFILE`), an entry of `poll`
//! with a negative number is passed over, and `select` answers all three sets. Until 2026-12-25 only the first 256
//! entries (`select`: 1024 numbers) were looked at – an event of any other was never told –, a negative number
//! counted as ready at once, and the third set came back as it was given. What the kernel gathers for the
//! call belongs to the caller's group and can be refused (`ENOMEM`, OFFEN-PLAN 7.7).

use super::*;

/// What `ready_of` answers for a descriptor that is not open (`POLLNVAL`).
const NOT_OPEN: u32 = 0x20;
/// What counts as ready in the sets of `select`: to read, to write, exceptional (as Linux' `POLLIN_SET` and so on).
const COUNTS: [u32; 3] = [0x19, 0x0c, 0x02];

pub(super) fn sys_poll(fds: u64, n: u64, timeout: i64) -> Res {
    if n > with(|p| p.g.rlim.weich(crate::rlimit::NOFILE))
        .unwrap_or(0)
        .min(proc::MAX_FDS as u64)
    {
        return Res::Val(-EINVAL);
    }
    let Some(mut list) = get(fds, n as usize * 8) else {
        return Res::Val(-EFAULT);
    };
    let number = |c: &[u8]| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as i64;
    let Some(mut asked) = crate::mem::try_with_capacity(n as usize) else {
        return Res::Val(-ENOMEM);
    };
    asked.extend(list.chunks_exact(8).map(number).filter(|&fd| fd >= 0));
    let seen = watch_fds(&asked, None);
    poll_input();
    let inp = input_ready();
    let mut ready = 0;
    for c in list.chunks_exact_mut(8) {
        let (fd, events) = (number(c), u16::from_le_bytes([c[4], c[5]]) as u32);
        let got = if fd < 0 {
            0
        } else {
            ready_of(fd, events, inp) as u16
        };
        c[6..8].copy_from_slice(&got.to_le_bytes());
        ready += (got != 0) as i64;
    }
    let answer = |v: i64| Res::Val(if put(fds, &list) { v } else { -EFAULT });
    if ready > 0 || timeout == 0 {
        poll_done();
        return answer(ready);
    }
    let timer = with(|p| timer_deadline(p, &asked)).unwrap_or(0);
    match poll_wait(timeout, timer, seen) {
        Res::Val(v) => answer(v),
        waits => waits,
    }
}

/// `sets`: where the caller's sets lie (0: none) – to read, to write, exceptional.
pub(super) fn sys_select(n: u64, sets: [u64; 3], timeout_ms: i64) -> Res {
    if (n as i32) < 0 {
        return Res::Val(-EINVAL);
    }
    let n = (n as u32 as usize).min(proc::MAX_FDS);
    let mut want: [Vec<u8>; 3] = Default::default();
    for (set, &at) in want.iter_mut().zip(&sets).filter(|(_, &at)| at != 0) {
        let Some(b) = get(at, n.div_ceil(64) * 8) else {
            return Res::Val(-EFAULT);
        };
        *set = b;
    }
    let has = |set: &[u8], i: usize| set.get(i / 8).is_some_and(|b| b & 1 << (i % 8) != 0);
    let named = |i: &usize| want.iter().any(|set| has(set, *i));
    let Some(mut asked) = crate::mem::try_with_capacity((0..n).filter(named).count()) else {
        return Res::Val(-ENOMEM);
    };
    asked.extend((0..n).filter(named).map(|i| i as i64));
    let seen = watch_fds(&asked, None);
    poll_input();
    let inp = input_ready();
    let mut ready = 0;
    for &fd in &asked {
        let got = ready_of(fd, 7, inp);
        if got & NOT_OPEN != 0 {
            poll_done();
            return Res::Val(-EBADF);
        }
        for (set, counts) in want.iter_mut().zip(COUNTS) {
            let i = fd as usize;
            if has(set, i) {
                if got & counts != 0 {
                    ready += 1;
                } else {
                    set[i / 8] &= !(1 << (i % 8));
                }
            }
        }
    }
    let answer = |v: i64| {
        let told = want
            .iter()
            .zip(sets)
            .all(|(set, at)| at == 0 || put(at, set));
        Res::Val(if told { v } else { -EFAULT })
    };
    if ready > 0 || timeout_ms == 0 {
        poll_done();
        return answer(ready);
    }
    let timer = with(|p| timer_deadline(p, &asked)).unwrap_or(0);
    match poll_wait(timeout_ms, timer, seen) {
        Res::Val(v) => answer(v),
        waits => waits,
    }
}
