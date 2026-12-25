//! `memory.high` (OFFEN-PLAN 7.7, docs/archiv/integration/kernel-memory-groups.md, Design 11): the size at which a
//! group is slowed down – never refused memory, never ended.
//!
//! A system call or page fault that leaves a group above its `memory.high` first takes back what can be taken
//! back (`reclaim.rs`). If the group is still above, the thread waits before it goes on: the further above
//! the bound and the more the group grew, the longer, at most [`LONGEST_MS`] at once. So whoever watches the
//! group (a service manager, the program itself through `memory.events`) has time to act before the group
//! meets its `memory.max`. The wait begins with the call done, so the call is not repeated and no signal cuts
//! it short; only the end of the process does.

use super::{chain, is_live, memory, reclaim, GroupError, MAX_GROUPS, NO_LIMIT, ROOT};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Growth above the bound that costs one wait.
const STEP: u64 = 256 << 10;
/// Longest wait at once (as Linux).
pub const LONGEST_MS: u64 = 2000;

struct High {
    /// `memory.high` ([`NO_LIMIT`]: none).
    bound: AtomicU64,
    /// Size from which the next wait is due (0: at once above the bound).
    next: AtomicU64,
    /// Times the group was found above the bound (`memory.events`).
    met: AtomicU64,
}

static HIGH: [High; MAX_GROUPS] = [const { High { bound: AtomicU64::new(NO_LIMIT), next: AtomicU64::new(0), met: AtomicU64::new(0) } }; MAX_GROUPS];
/// Groups with a `memory.high` (nobody asks further while this is 0).
static SET: AtomicU64 = AtomicU64::new(0);

/// Whether any group has a `memory.high`.
pub fn any() -> bool {
    SET.load(Relaxed) != 0
}

fn high(g: u16) -> &'static High {
    &HIGH[g as usize % MAX_GROUPS]
}

pub fn get(g: u16) -> u64 {
    high(g).bound.load(Relaxed)
}

/// Times the group was found above its bound.
pub fn met(g: u16) -> u64 {
    high(g).met.load(Relaxed)
}

/// Sets `memory.high`; any value, also below what the group uses now.
pub fn set(g: u16, bound: u64) -> Result<(), GroupError> {
    if !is_live(g) || g == ROOT {
        return Err(GroupError::Invalid);
    }
    put(g, bound);
    Ok(())
}

fn put(g: u16, bound: u64) {
    let h = high(g);
    h.next.store(0, Relaxed);
    match (h.bound.swap(bound, Relaxed) == NO_LIMIT, bound == NO_LIMIT) {
        (true, false) => {
            SET.fetch_add(1, Relaxed);
        }
        (false, true) => {
            SET.fetch_sub(1, Relaxed);
        }
        _ => {}
    }
}

/// A new group starts with nothing of what the slot held before (`tree::create`).
pub(super) fn reset(g: u16) {
    put(g, NO_LIMIT);
    high(g).met.store(0, Relaxed);
}

/// How long a thread waits whose group is `over` bytes above `bound` and grew by `grown` since the last wait
/// (ms): 64 s × (over / bound)² for each [`STEP`], as Linux – 6 ms at one per cent, 640 ms at ten.
fn wait_ms(over: u64, bound: u64, grown: u64) -> u64 {
    let part = ((over as u128) << 20) / bound.max(1) as u128;
    let steps = grown.div_ceil(STEP).clamp(1, 1 << 20) as u128;
    let ms = (part.min(1 << 24).pow(2) * 64_000 * steps) >> 40;
    ms.min(LONGEST_MS as u128) as u64
}

/// After a system call or a page fault of a thread of group `g` that needed memory: how long it waits now (ms;
/// 0: not at all). Called where no lock is held.
pub fn brake(g: u16) -> u64 {
    if !any() {
        return 0;
    }
    chain(g).map(brake_at).max().unwrap_or(0)
}

fn brake_at(x: u16) -> u64 {
    let h = high(x);
    let (bound, next) = (h.bound.load(Relaxed), h.next.load(Relaxed));
    let used = memory(x);
    if used <= bound {
        if next != 0 {
            h.next.store(0, Relaxed);
        }
        return 0;
    }
    if used < next {
        return 0;
    }
    h.met.fetch_add(1, Relaxed);
    reclaim::take(x, used - bound);
    let used = memory(x);
    if used <= bound {
        h.next.store(0, Relaxed);
        return 0;
    }
    h.next.store(used + STEP, Relaxed);
    let grown = if next == 0 { used - bound } else { used.saturating_sub(next - STEP) };
    wait_ms(used - bound, bound, grown)
}
