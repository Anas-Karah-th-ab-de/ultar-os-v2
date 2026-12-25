//! Processor time of the groups (OFFEN-PLAN 7.7, docs/archiv/integration/kernel-memory-groups.md, Design 10):
//! `cpu.weight`, how a busy machine is divided, and `cpu.max`, how much a group gets at most.
//!
//! **Weight.** Every group has a clock that moves with the processor time of its threads and of the groups below
//! it – the slower the heavier the group (`time × 100 / weight`). Where threads of several groups are ready, the
//! scheduler goes down the tree from the root and takes at each level the child whose clock is furthest behind
//! ([`order`]); within one group its threads take turns as ever. Threads that are direct members of a group
//! stand beside its child groups like one child of weight 100.
//! The clocks compare only who wants a processor at the same time ([`present`]): a group that slept comes back
//! where the others are ([`arrive`]) – it has nothing of what it saved up meanwhile, and who had the machine alone
//! until then pays nothing for that; and nobody is ahead or behind by more than [`APART_US`] of its own processor
//! time – one that cannot use its share (a single thread) does not collect it.
//! Real-time threads and the background class are chosen before that (`prio.rs`; the background class has
//! clocks of its own), and every 16th pick asks neither class nor weight, so nobody waits for ever.
//!
//! **Bound.** `cpu.max` gives a group `quota` µs of processor time – of all processors together – in
//! every `period` µs. Whoever has used it up stands still until the next period ([`stopped`]); time used
//! beyond it (a thread runs to its next timer tick, on every core) is owed and taken off the next periods,
//! so the bound holds on average however many cores there are. The clocks below such a group stand still with
//! it: nobody there missed anything, so nobody comes back ([`halted`]).
//!
//! Everything here is called with the process table locked (the scheduler and its bookings); the files only
//! set weight and bound.

use super::{chain, is_live, parent, GroupError, FIXED, MAX_DEPTH, MAX_GROUPS, NO_LIMIT, ROOT};
use core::cmp::Ordering;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// Weight of a group nobody set one for, as Linux.
pub const WEIGHT: u64 = 100;
/// Length of a period nobody set one for (µs), as Linux.
pub const PERIOD_US: u64 = 100_000;
/// The clocks count time stamp ticks in steps of 16: a group of weight 1 that kept 16 processors busy ran a
/// 64-bit clock over after a month and a half.
const COARSE: u64 = 16;

/// Furthest two clocks of one level stand apart, in processor time of the group that is ahead or behind (µs).
const APART_US: u64 = 1_000_000;
/// Without a look of the scheduler for this long (µs) nobody waited for a processor meanwhile: a slice is 20 ms.
const QUIET_US: u64 = 50_000;
/// Classes with an order by weight (`prio::Tune::class` 1 and 2).
const CLASSES: usize = 2;

/// One of those a group's processor time is divided among: a child group, or its direct members together.
struct Line {
    /// Processor time in time stamp ticks / [`COARSE`] × [`WEIGHT`] / weight.
    clock: AtomicU64,
    /// The last look ([`LOOK`]) at which a thread of it had a processor or waited for one, and at which one waited.
    seen: AtomicU64,
    waits: AtomicU64,
    /// The look at which it came back (the one before found nothing of it), and who else did ([`CAME`]).
    back: AtomicU64,
    next: AtomicU32,
}

/// What a look of the scheduler finds among the lines of one group: (look, lowest clock) of those that wait, and of
/// all, each without those that just came back.
struct Order {
    waiting: [AtomicU64; 2],
    active: [AtomicU64; 2],
    /// The last look that found a line of it, and the one that did before.
    told: [AtomicU64; 2],
    /// Where the order stood last, and the furthest any clock of it came.
    at: AtomicU64,
    last: AtomicU64,
}

struct Cpu {
    weight: AtomicU64,
    own: [Line; CLASSES],
    direct: [Line; CLASSES],
    order: [Order; CLASSES],
    /// `cpu.max` as it was written (µs), and in time stamp ticks: at most `quota` in every `period`
    /// ([`NO_LIMIT`]: no bound).
    written: [AtomicU64; 2],
    quota: AtomicU64,
    period: AtomicU64,
    /// Start of the period now, time used in it, and since when the group stands still (0: it does not).
    since: AtomicU64,
    spent: AtomicU64,
    still: AtomicU64,
    /// The last look before it was stopped ([`halted`]).
    halted: AtomicU64,
    /// Periods, times it was stopped, time stamp ticks it stood still (`cpu.stat`).
    stat: [AtomicU64; 3],
}

impl Line {
    const fn new() -> Line {
        Line { clock: AtomicU64::new(0), seen: AtomicU64::new(0), waits: AtomicU64::new(0), back: AtomicU64::new(0), next: AtomicU32::new(0) }
    }
}

impl Order {
    const fn new() -> Order {
        Order {
            waiting: [const { AtomicU64::new(0) }; 2],
            active: [const { AtomicU64::new(0) }; 2],
            told: [const { AtomicU64::new(0) }; 2],
            at: AtomicU64::new(0),
            last: AtomicU64::new(0),
        }
    }
}

static CPU: [Cpu; MAX_GROUPS] = [const {
    Cpu {
        weight: AtomicU64::new(WEIGHT),
        own: [const { Line::new() }; CLASSES],
        direct: [const { Line::new() }; CLASSES],
        order: [const { Order::new() }; CLASSES],
        written: [AtomicU64::new(NO_LIMIT), AtomicU64::new(PERIOD_US)],
        quota: AtomicU64::new(NO_LIMIT),
        period: AtomicU64::new(0),
        since: AtomicU64::new(0),
        spent: AtomicU64::new(0),
        still: AtomicU64::new(0),
        halted: AtomicU64::new(0),
        stat: [const { AtomicU64::new(0) }; 3],
    }
}; MAX_GROUPS];

/// Looks of the scheduler since the start, of all cores, and the time of the last one (time stamp).
static LOOK: AtomicU64 = AtomicU64::new(1);
static LOOKED: AtomicU64 = AtomicU64::new(0);
/// The lines that came back at the look now: a list through [`Line::next`] ([`name`]; 0: its end).
static CAME: AtomicU32 = AtomicU32::new(0);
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
    c.stat.iter().chain([&c.halted]).for_each(|a| a.store(0, Relaxed));
    for l in c.own.iter().chain(&c.direct) {
        [&l.clock, &l.seen, &l.waits, &l.back].into_iter().for_each(|a| a.store(0, Relaxed));
    }
    for o in &c.order {
        o.waiting.iter().chain(&o.active).chain(&o.told).chain([&o.at, &o.last]).for_each(|a| a.store(0, Relaxed));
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
    let old = cpu(g).weight.swap(weight, Relaxed);
    // what it is ahead of its siblings was counted at the old weight
    for (line, order) in cpu(g).own.iter().zip(&cpu(parent(g)).order) {
        let (clock, at) = (line.clock.load(Relaxed), order.at.load(Relaxed));
        if clock > at {
            line.clock.store(at + scaled(clock - at, old, weight), Relaxed);
        }
    }
    Ok(())
}

/// `x × a / b` without an overflow in between.
fn scaled(x: u64, a: u64, b: u64) -> u64 {
    (x as u128 * a as u128 / b.max(1) as u128).min(u64::MAX as u128) as u64
}

/// The index of an ordered class; `None`: real time.
fn ordered(class: u8) -> Option<usize> {
    (class as usize).checked_sub(1).filter(|&c| c < CLASSES)
}

/// A look of the scheduler begins; its number, for [`present`] and [`order`]. After a quiet time a number is left
/// out, so that everybody comes back: who left while nobody else had to wait was never missed.
pub fn look() -> u64 {
    let t = crate::arch::rdtsc();
    let n = 1 + (t.saturating_sub(LOOKED.swap(t, Relaxed)) > ticks(QUIET_US)) as u64;
    LOOK.fetch_add(n, Relaxed) + n
}

/// Where a thread of group `g` is counted, upwards to the root: among the direct members of its group (`false`), then
/// with its group among the siblings of that (`true`), and so on.
fn stands(g: u16) -> impl Iterator<Item = (u16, bool)> {
    core::iter::once((g, false)).chain(chain(g).take_while(|&x| x != ROOT).map(|x| (x, true)))
}

/// The line of such a place in class index `c`, and the order it stands in.
fn line(x: u16, own: bool, c: usize) -> (&'static Line, &'static Order) {
    if own {
        (&cpu(x).own[c], &cpu(parent(x)).order[c])
    } else {
        (&cpu(x).direct[c], &cpu(x).order[c])
    }
}

/// The number of such a place in the list of [`CAME`]; [`named`]: the place of a number.
fn name(x: u16, own: bool, c: usize) -> u32 {
    ((x as u32) << 2 | (own as u32) << 1 | c as u32) + 1
}

fn named(n: u32) -> (&'static Line, &'static Order) {
    let n = n - 1;
    line((n >> 2) as u16, n & 2 != 0, n as usize & 1)
}

/// Look `now` finds a thread of group `g` in class `class` that has a processor or, `waits`, is ready for one. Told
/// for every such thread; then [`arrive`], then [`order`].
pub fn present(g: u16, class: u8, waits: bool, now: u64) {
    let Some(c) = ordered(class) else { return };
    for (x, own) in stands(g) {
        let (line, order) = line(x, own, c);
        // (who was told already at this look, was told on all levels above as well)
        if line.waits.load(Relaxed) == now || !waits && line.seen.load(Relaxed) == now {
            return;
        }
        let last = line.seen.swap(now, Relaxed);
        if last != now {
            if order.told[0].load(Relaxed) != now {
                order.told[1].store(order.told[0].swap(now, Relaxed), Relaxed);
            }
            let above = if own { parent(x) } else { x };
            if last + 1 != now && !(order.told[1].load(Relaxed) == last && halted(above, last)) {
                line.back.store(now, Relaxed);
                line.next.store(CAME.swap(name(x, own, c), Relaxed), Relaxed);
            }
            lowest(&order.active, line, now);
        }
        if waits {
            line.waits.store(now, Relaxed);
            lowest(&order.waiting, line, now);
        }
    }
}

/// Whether `g` or a group above it was stopped by its `cpu.max` right after look `last`: who was found then and has
/// not been since stood still with everybody else there. (Taken for back in every period, a group of one process
/// next to one of five got a sixth of their common time in place of the quarter one of four processors has.)
fn halted(g: u16, last: u64) -> bool {
    last != 0 && BOUND.load(Relaxed) != 0 && chain(g).any(|x| cpu(x).halted.load(Relaxed) == last)
}

/// Everybody of look `now` was told: those that came back stand where the others are – or, with nobody else there,
/// where the furthest one stopped – unless they were ahead of that.
pub fn arrive(now: u64) {
    let mut n = CAME.swap(0, Relaxed);
    while n != 0 {
        let (line, order) = named(n);
        n = line.next.load(Relaxed);
        let at = found(&order.active, now).unwrap_or(order.last.load(Relaxed));
        line.clock.fetch_max(at, Relaxed);
        order.at.fetch_max(at, Relaxed);
    }
}

/// Keeps the lowest clock of look `now` in `slot`; a line that just came back does not count.
fn lowest(slot: &[AtomicU64; 2], line: &Line, now: u64) {
    let clock = line.clock.load(Relaxed);
    if line.back.load(Relaxed) != now && (slot[0].swap(now, Relaxed) != now || clock < slot[1].load(Relaxed)) {
        slot[1].store(clock, Relaxed);
    }
}

/// The lowest clock look `now` found, if any.
fn found(slot: &[AtomicU64; 2], now: u64) -> Option<u64> {
    (slot[0].load(Relaxed) == now).then(|| slot[1].load(Relaxed))
}

/// Where `line`, of a group of weight `weight`, stands in `order` at look `now`; its clock is set there.
fn place(line: &Line, weight: u64, order: &Order, now: u64) -> u64 {
    let at = found(&order.waiting, now).or(found(&order.active, now)).unwrap_or(order.at.load(Relaxed));
    order.at.store(at, Relaxed);
    let apart = scaled(ticks(APART_US) / COARSE, WEIGHT, weight);
    let clock = line.clock.load(Relaxed).clamp(at.saturating_sub(apart), at.saturating_add(apart));
    line.clock.store(clock, Relaxed);
    clock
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

/// Which of the groups `a` and `b`, both with a ready thread of class `class`, is further behind its share at look
/// `now` (`Less`: `a`, it goes first).
pub fn order(a: u16, b: u16, class: u8, now: u64) -> Ordering {
    let Some(c) = ordered(class).filter(|_| a != b) else { return Ordering::Equal };
    let (a, b) = (way(a), way(b));
    // (both begin at the root, so the first step in which they differ has one above it)
    let mut k = 1;
    while k < a.1 && k < b.1 && a.0[k] == b.0[k] {
        k += 1;
    }
    // at the end of a way stand the direct members of the group it ends in
    let at = |(way, n): &([u16; MAX_DEPTH + 2], usize)| {
        let own = k < *n;
        let x = if own { way[k] } else { way[k - 1] };
        let (line, order) = line(x, own, c);
        place(line, if own { weight(x) } else { WEIGHT }, order, now)
    };
    at(&a).cmp(&at(&b))
}

/// Books `ran` time stamp ticks of a thread of group `g` in class `class`.
pub fn ran(g: u16, class: u8, ran: u64) {
    if let Some(c) = ordered(class) {
        for (x, own) in stands(g) {
            let (line, order) = line(x, own, c);
            let more = scaled(ran / COARSE, WEIGHT, if own { weight(x) } else { WEIGHT });
            order.last.fetch_max(line.clock.fetch_add(more, Relaxed) + more, Relaxed);
        }
    }
    if BOUND.load(Relaxed) != 0 {
        chain(g).map(cpu).filter(|k| k.quota.load(Relaxed) != NO_LIMIT).for_each(|k| spend(k, ran));
    }
}

// ------------------------------------------------------------------ bound

/// A group with a `cpu.max` used `ran` time stamp ticks: once its quota is gone it stands still.
fn spend(c: &Cpu, ran: u64) {
    let now = crate::arch::rdtsc();
    renew(c, now);
    if c.spent.fetch_add(ran, Relaxed) + ran >= c.quota.load(Relaxed) && c.still.load(Relaxed) == 0 {
        c.still.store(now, Relaxed);
        c.halted.store(LOOK.load(Relaxed), Relaxed);
        c.stat[1].fetch_add(1, Relaxed);
    }
}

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
