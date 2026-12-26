//! How busy the machine is, as `/proc/loadavg` and `sysinfo` tell it (`uptime`, `make -l`, `ninja -l` go by that): threads
//! that run or could, and those in a wait that no signal ends, looked at every five seconds and averaged over one, five and
//! fifteen minutes in Linux' steps (its kernel/sched/loadavg.c). Until 26.12.2026 it was always 0.00.

use super::{list, Proc, State, Wait};
use alloc::boxed::Box;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Between two looks, in ms: a little over five seconds, or they would keep step with what happens every second.
const EVERY: u64 = 5_004;
/// One, in the averages: eleven bits after the point.
const ONE: u64 = 1 << 11;
/// What is left of one after a step: e^(-5 s / 1 min), and for five and fifteen minutes.
const LEFT: [u64; 3] = [1884, 2014, 2037];
/// After so many steps with nobody running nothing is left of any load.
const ALL_GONE: u64 = 4_000;

static AVERAGES: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// When to look again (`uptime_ms`).
static DUE: AtomicU64 = AtomicU64::new(EVERY);

/// Whether the thread runs, or could if a processor were free.
pub(super) fn runs(p: &Proc) -> bool {
    matches!(p.state, State::Running(_)) || p.state == State::Ready && !p.held()
}

/// The look, in a pass over the processes: before it wakes anybody (who was woken just now did not wait for a processor).
pub(super) fn look(ps: &[Box<Proc>]) {
    let (now, due) = (crate::arch::uptime_ms(), DUE.load(Relaxed));
    if now < due {
        return;
    }
    // (no pass for longer than that: there was nobody who could have run)
    let missed = (now - due) / EVERY;
    DUE.store(due + (missed + 1) * EVERY, Relaxed);
    let busy = ps.iter().filter(|p| runs(p) || matches!(p.state, State::Blocked(Wait::Vfork(_) | Wait::Brake(_)))).count() as u64;
    for (average, left) in AVERAGES.iter().zip(LEFT) {
        let before = (0..missed.min(ALL_GONE)).fold(average.load(Relaxed), |a, _| step(a, left, 0));
        average.store(step(before, left, busy * ONE), Relaxed);
    }
}

fn step(average: u64, left: u64, busy: u64) -> u64 {
    // (rounded towards what is there now, or an average would never reach it)
    let up = if busy >= average { ONE - 1 } else { 0 };
    (average * left + busy * (ONE - left) + up) / ONE
}

/// The averages for `sysinfo`: sixteen bits after the point.
pub fn averages() -> [u64; 3] {
    [0, 1, 2].map(|i| AVERAGES[i].load(Relaxed) << 5)
}

/// The line of `/proc/loadavg`: the averages; how many of the threads the reader sees run or could, and all of them; and the
/// number that was given last where the reader counts.
pub fn text() -> String {
    let (running, all, last) = list::threads();
    let [one, five, fifteen] = [0, 1, 2].map(|i| {
        let a = AVERAGES[i].load(Relaxed) + ONE / 200;
        alloc::format!("{}.{:02}", a / ONE, a % ONE * 100 / ONE)
    });
    alloc::format!("{one} {five} {fifteen} {running}/{all} {last}\n")
}
