//! The alarms of a group that is put to sleep (`groups/freeze.rs`, OFFEN-PLAN 3.2): when its first wait ends
//! that still has long to go.

use super::{FdKind, Proc, State, Wait, PROCS};

/// When the wait of thread `p` ends by itself (ms since start), if it has a time limit.
fn wait_ends(p: &Proc) -> Option<u64> {
    let State::Blocked(w) = p.state else { return None };
    match w {
        Wait::Sleep(t) | Wait::Futex(_, t, ..) | Wait::Poll(_, t) => Some(t).filter(|&t| t != 0),
        _ => None,
    }
}

/// The first end of a wait or a timer (`timerfd`) at `from` (ms since start) or later in group `g` and the
/// groups below it.
pub fn first_in(g: u16, from: u64) -> Option<u64> {
    let mut first = None;
    let mut take = |t: u64| {
        if t >= from && first.is_none_or(|f| t < f) {
            first = Some(t);
        }
    };
    for p in PROCS.lock().iter().filter(|p| crate::groups::within(p.g.res, g)) {
        wait_ends(p).into_iter().for_each(&mut take);
        // (a poll that looks again after a second is ready for a moment, `RECHECK_MS`)
        p.poll_dl.into_iter().for_each(|(_, end)| take(end));
        // the descriptors belong to the whole process: looked at once
        if p.pid == p.tgid {
            for fd in p.g.fds.iter().flatten() {
                if let FdKind::TimerFd(t) = &fd.kind {
                    take(t.lock().0);
                }
            }
        }
    }
    first
}
