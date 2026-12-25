//! Taking back what the kernel holds without need (OFFEN-PLAN 7.7, docs/archiv/integration/kernel-memory-groups.md,
//! Design 11), before a program is slowed down (`high.rs`), refused memory or ended (`oom.rs`):
//!
//! * pages of a large file that was opened for reading (`bigfile.rs`) and that no program has mapped: the disk
//!   still holds them, and the next read brings them back;
//! * before a program is ended because the machine is short, also the ext4 metadata cache (`ext4.rs`, at
//!   most 4 MiB, the kernel's own).
//!
//! What a program has mapped or wrote, and what lies in a RAM file, is in use and stays. Call where no lock is
//! held: the last reader of a file may be gone by the time its pages are looked at, and then the file is closed
//! here (so nothing is taken back while a driver's thread runs on loan, `proc/lend.rs`: the core that lends
//! holds locks of the file systems).

use super::{chain, memory, memory_max, policy, within, MAX_GROUPS, NO_LIMIT, ROOT};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Bytes given back since the start, and the times something was (`/proc/ultar/gruppen`).
static BACK: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// When a group that is near its limit is looked at again after a look that brought nothing (ms since start).
static AGAIN: [AtomicU64; MAX_GROUPS] = [const { AtomicU64::new(0) }; MAX_GROUPS];
const AGAIN_MS: u64 = 100;
/// Distance that is kept to a bound where it can be kept, at most.
const DISTANCE: u64 = 16 << 20;

pub fn counters() -> (u64, u64) {
    (BACK[0].load(Relaxed), BACK[1].load(Relaxed))
}

fn count(got: u64) -> u64 {
    if got > 0 {
        BACK[0].fetch_add(got, Relaxed);
        BACK[1].fetch_add(1, Relaxed);
    }
    got
}

/// Takes back up to `want` bytes of file pages charged to `g` or a group below it (the root: to anybody). The
/// bytes that came back.
pub fn take(g: u16, want: u64) -> u64 {
    let mut left = want.div_ceil(crate::mem::PAGE) as usize;
    let mut got = 0;
    if crate::memfd::clean_pages() == 0 || crate::proc::lend::active() {
        return 0;
    }
    for file in crate::heap::kernel(crate::bigfile::open_now) {
        let n = file.give_back(left, &|owner| within(owner, g));
        got += n as u64 * crate::mem::PAGE;
        left -= n.min(left);
        if left == 0 {
            break;
        }
    }
    count(got)
}

/// Before the kernel ends somebody for the machine's sake: takes back everything it can. Whether that was
/// enough.
pub fn instead_of_ending() -> bool {
    let files = take(ROOT, policy::low() + DISTANCE);
    let disk = if crate::proc::lend::active() { 0 } else { count(crate::ext4::cache_drop()) };
    files + disk > 0 && policy::recovered()
}

/// Keeps `g` at `want` bytes from a bound, as far as that is possible.
fn keep(g: u16, want: u64) {
    let (again, now) = (&AGAIN[g as usize % MAX_GROUPS], crate::arch::uptime_ms());
    if now >= again.load(Relaxed) && take(g, want) == 0 {
        again.store(now + AGAIN_MS, Relaxed);
    }
}

/// Before a system call of a thread of group `g`: where a `memory.max` or the end of the machine's memory is
/// near, what can be taken back goes now – nobody is refused memory for pages that only passed through.
pub fn before_call(g: u16) {
    if crate::memfd::clean_pages() == 0 {
        return;
    }
    if crate::mem::free_bytes() < policy::low() {
        keep(ROOT, DISTANCE);
    }
    if !super::limits_set() {
        return;
    }
    for x in chain(g) {
        let max = memory_max(x);
        let distance = (max / 8).min(DISTANCE);
        if max != NO_LIMIT && memory(x) > max - distance {
            keep(x, distance);
        }
    }
}

/// A page fault of a thread of group `g` got no page: whether something came back, so that it is worth
/// another try. `limit`: a `memory.max` on the way up refused it, else the state of the whole machine did.
pub fn after_refusal(g: u16, limit: bool) -> bool {
    if !limit {
        return take(ROOT, DISTANCE) > 0;
    }
    chain(g).filter(|&x| memory_max(x) != NO_LIMIT).map(|x| take(x, (memory_max(x) / 8).min(DISTANCE))).sum::<u64>() > 0
}
