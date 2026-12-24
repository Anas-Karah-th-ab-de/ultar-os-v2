//! Processor time of the groups (OFFEN-PLAN 7.7, docs/integration/kernel-memory-groups.md, Design 10):
//! `cpu.weight`, how a busy machine is divided, and `cpu.max`, how much a group gets at most.
//!
//! **Weight.** Every group has a clock ([`Cpu::clock`]) that moves with the processor time of its threads and
//! of the groups below it – the slower the heavier the group (`time × 100 / weight`). Where threads of
//! several groups are ready, the scheduler goes down the tree from the root and takes at each level the
//! child whose clock is furthest behind ([`before`]); within one group its threads take turns as ever.
//! Threads that are direct members of a group stand beside its child groups like one child of weight 100.
//! A group that slept does not save up: its clock counts at least as far as the one served last beside
//! it ([`Cpu::served`]). Real-time threads and the background class are chosen before that (`prio.rs`), and
//! every 16th pick asks neither class nor weight, so nobody waits for ever.
//!
//! **Bound.** `cpu.max` gives a group `quota` µs of processor time – of all processors together – in
//! every `period` µs. Whoever has used it up stands still until the next period ([`stopped`]); time used
//! beyond it (a thread runs to its next timer tick, on every core) is owed and taken off the next periods,
//! so the bound holds on average however many cores there are.
//!
//! Everything here is called with the process table locked (the scheduler and its bookings); the files only
//! set weight and bound.

use super::{chain, is_live, GroupError, FIXED, MAX_DEPTH, MAX_GROUPS, NO_LIMIT, ROOT};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Weight of a group nobody set one for, as Linux.
pub const WEIGHT: u64 = 100;
/// Length of a period nobody set one for (µs), as Linux.
pub const PERIOD_US: u64 = 100_000;
/// The clocks count time stamp ticks in steps of 16: a group of weight 1 that kept 16 processors busy ran a
/// 64-bit clock over after a month and a half.
const COARSE: u64 = 16;

struct Cpu {
    weight: AtomicU64,
    /// Processor time of the group and the groups below it, in time stamp ticks / [`COARSE`] × [`WEIGHT`] /
    /// weight.
    clock: AtomicU64,
    /// The same of the threads that are direct members, at weight [`WEIGHT`].
    direct: AtomicU64,
    /// Where the clock of the child served last stood (see the module).
    served: AtomicU64,
    /// `cpu.max` as it was written (µs), and in time stamp ticks: at most `quota` in every `period`
    /// ([`NO_LIMIT`]: no bound).
    written: [AtomicU64; 2],
    quota: AtomicU64,
    period: AtomicU64,
    /// Start of the period now, time used in it, and since when the group stands still (0: it does not).
    since: AtomicU64,
    spent: AtomicU64,
    still: AtomicU64,
    /// Periods, times it was stopped, time stamp ticks it stood still (`cpu.stat`).
    stat: [AtomicU64; 3],
}

static CPU: [Cpu; MAX_GROUPS] = [const {
    Cpu {
        weight: AtomicU64::new(WEIGHT),
        clock: AtomicU64::new(0),
        direct: AtomicU64::new(0),
        served: AtomicU64::new(0),
        written: [AtomicU64::new(NO_LIMIT), AtomicU64::new(PERIOD_US)],
        quota: AtomicU64::new(NO_LIMIT),
        period: AtomicU64::new(0),
        since: AtomicU64::new(0),
        spent: AtomicU64::new(0),
        still: AtomicU64::new(0),
        stat: [const { AtomicU64::new(0) }; 3],
    }
}; MAX_GROUPS];

/// Groups with a `cpu.max` (the scheduler asks nothing while this is 0).
static BOUND: AtomicU64 = AtomicU64::new(0);

fn cpu(g: u16) -> &'static Cpu {
    &CPU[g as usize % MAX_GROUPS]
}

fn ticks(us: u64) -> u64 {
    (us as u128 * crate::arch::tsc_khz() as u128 / 1000) as u64
}

fn micros(ticks: u64) -> u64 {
    crate::acct::ns(ticks) / 1000
}

/// Whether threads of `g` get no processor now: put to sleep (`freeze.rs`) or out of time (`cpu.max`).
pub fn stands_still(g: u16) -> bool {
    super::freeze::held(g) || stopped(g)
}

/// A new group starts with nothing of what the slot held before (`tree::create`).
pub(super) fn reset(g: u16) {
    let c = cpu(g);
    let _ = set_max(g, NO_LIMIT, PERIOD_US);
    c.weight.store(WEIGHT, Relaxed);
    for a in [&c.clock, &c.direct, &c.served, &c.stat[0], &c.stat[1], &c.stat[2]] {
        a.store(0, Relaxed);
    }
}

// ------------------------------------------------------------------ weight

pub fn weight(g: u16) -> u64 {
    cpu(g).weight.load(Relaxed)
}

/// Sets `cpu.weight` (1 to 10000, as Linux).
pub fn set_weight(g: u16, weight: u64) -> Result<(), GroupError> {
    if !is_live(g) || g == ROOT || !(1..=10_000).contains(&weight) {
        return Err(GroupError::Invalid);
    }
    cpu(g).weight.store(weight, Relaxed);
    Ok(())
}

/// The groups from the root down to `g`, and how many.
fn way(g: u16) -> ([u16; MAX_DEPTH + 2], usize) {
    let mut out = [ROOT; MAX_DEPTH + 2];
    let n = chain(g).count().min(out.len());
    for (x, slot) in chain(g).zip(out[..n].iter_mut().rev()) {
        *slot = x;
    }
    (out, n)
}

/// Where the clock of the entry at step `k` of a way stands: that child group's, or – at the way's end – the
/// one of the direct members of the group the way ends in.
fn stands((way, n): &([u16; MAX_DEPTH + 2], usize), k: usize) -> u64 {
    let above = cpu(way[k - 1]);
    let own = if k < *n { &cpu(way[k]).clock } else { &above.direct };
    own.load(Relaxed).max(above.served.load(Relaxed))
}

/// Whether a ready thread of group `a` goes before one of group `b`.
pub fn before(a: u16, b: u16) -> bool {
    if a == b {
        return false;
    }
    let (a, b) = (way(a), way(b));
    // (both begin at the root, so the first step in which they differ has one above it)
    let mut k = 1;
    while k < a.1 && k < b.1 && a.0[k] == b.0[k] {
        k += 1;
    }
    stands(&a, k) < stands(&b, k)
}

/// The scheduler took a thread of group `g` because its turn came by the clocks: who sleeps now and comes
/// later stands at least here.
pub fn served(g: u16) {
    let way = way(g);
    for k in 1..=way.1 {
        let at = stands(&way, k);
        let above = cpu(way.0[k - 1]);
        above.served.store(at, Relaxed);
        let own = if k < way.1 { &cpu(way.0[k]).clock } else { &above.direct };
        own.store(at, Relaxed);
    }
}

/// Books `ran` time stamp ticks of a thread of group `g`.
pub(super) fn ran(g: u16, ran: u64) {
    cpu(g).direct.fetch_add(ran / COARSE, Relaxed);
    let bound = BOUND.load(Relaxed) != 0;
    for x in chain(g) {
        let c = cpu(x);
        c.clock.fetch_add((ran / COARSE).saturating_mul(WEIGHT) / c.weight.load(Relaxed).max(1), Relaxed);
        if bound && c.quota.load(Relaxed) != NO_LIMIT {
            let now = crate::arch::rdtsc();
            renew(c, now);
            if c.spent.fetch_add(ran, Relaxed) + ran >= c.quota.load(Relaxed) && c.still.load(Relaxed) == 0 {
                c.still.store(now, Relaxed);
                c.stat[1].fetch_add(1, Relaxed);
            }
        }
    }
}

// ------------------------------------------------------------------ bound

/// Begins the periods that are due: each pays `quota` of what was used.
fn renew(c: &Cpu, now: u64) {
    let (quota, period, since) = (c.quota.load(Relaxed), c.period.load(Relaxed).max(1), c.since.load(Relaxed));
    let n = now.saturating_sub(since) / period;
    if n == 0 {
        return;
    }
    let spent = c.spent.load(Relaxed);
    c.since.store(since + n * period, Relaxed);
    c.spent.store(spent.saturating_sub(quota.saturating_mul(n)), Relaxed);
    // (periods in which nothing of the group ran are not counted, as Linux)
    c.stat[0].fetch_add(n.min(spent / quota.max(1) + 1), Relaxed);
    let still = c.still.load(Relaxed);
    if still != 0 && c.spent.load(Relaxed) < quota {
        c.still.store(0, Relaxed);
        c.stat[2].fetch_add(now.saturating_sub(still), Relaxed);
    }
}

/// Whether threads of `g` stand still because the group or one above it used up its `cpu.max`.
pub fn stopped(g: u16) -> bool {
    BOUND.load(Relaxed) != 0
        && chain(g).any(|x| {
            let c = cpu(x);
            c.quota.load(Relaxed) != NO_LIMIT && {
                renew(c, crate::arch::rdtsc());
                c.still.load(Relaxed) != 0
            }
        })
}

/// `cpu.max`: (quota – [`NO_LIMIT`]: none –, period) in µs.
pub fn max(g: u16) -> (u64, u64) {
    let c = cpu(g);
    (c.written[0].load(Relaxed), c.written[1].load(Relaxed))
}

/// Sets `cpu.max`: at least 1 ms (both, as Linux), the period at most 1 s. The fixed branches keep all of
/// the machine: a bound on `system` could stand in the way of whoever would take it off again.
pub fn set_max(g: u16, quota: u64, period: u64) -> Result<(), GroupError> {
    if g < FIXED || !(1000..=1_000_000).contains(&period) || quota < 1000 {
        return Err(GroupError::Invalid);
    }
    let c = cpu(g);
    c.written[0].store(quota, Relaxed);
    c.written[1].store(period, Relaxed);
    c.period.store(ticks(period), Relaxed);
    let new = if quota == NO_LIMIT { NO_LIMIT } else { ticks(quota.min(1 << 40)) };
    let old = c.quota.swap(new, Relaxed);
    match (old == NO_LIMIT, new == NO_LIMIT) {
        (true, false) => {
            c.spent.store(0, Relaxed);
            c.since.store(crate::arch::rdtsc(), Relaxed);
            BOUND.fetch_add(1, Relaxed);
        }
        (false, true) => {
            BOUND.fetch_sub(1, Relaxed);
            c.still.store(0, Relaxed);
        }
        _ => {}
    }
    Ok(())
}

/// Lines of `cpu.stat` about the bound: periods, times stopped, µs stood still.
pub fn stat_text(g: u16) -> alloc::string::String {
    let s = |i: usize| cpu(g).stat[i].load(Relaxed);
    alloc::format!("nr_periods {}\nnr_throttled {}\nthrottled_usec {}\n", s(0), s(1), micros(s(2)))
}

/// The value of `cpu.max` as the file shows it, and as it is written: `max`, `<quota>`, `<quota> <period>`.
pub fn max_text(g: u16) -> alloc::string::String {
    match max(g) {
        (NO_LIMIT, period) => alloc::format!("max {period}\n"),
        (quota, period) => alloc::format!("{quota} {period}\n"),
    }
}

/// Takes a written `cpu.max`.
pub fn write_max(g: u16, text: &str) -> Result<(), GroupError> {
    let mut w = text.split_ascii_whitespace();
    let number = |t: &str| t.parse::<u64>().map_err(|_| GroupError::Invalid);
    let quota = match w.next() {
        Some("max") => NO_LIMIT,
        Some(t) => number(t)?,
        None => return Err(GroupError::Invalid),
    };
    let period = w.next().map_or(Ok(max(g).1), number)?;
    if w.next().is_some() {
        return Err(GroupError::Invalid);
    }
    set_max(g, quota, period)
}
