//! How a busy machine is divided among groups (`kernel/ultar-kern/src/groups/share.rs`:
//! `cpu.weight`, `cpu.max`) under a model of the scheduler – `proc.rs` `run_one` and `on_timer` in
//! a few lines around the kernel's own file. Each scene is one of `grenztest anteile`, here with
//! one, two and four processors and without anything else on the machine.

use crate::groups::{create, share, NO_LIMIT};
use std::sync::{Mutex, MutexGuard};

/// A tick of the clock (`arch`): the time stamp counter runs at 1 GHz here.
const MS: u64 = 1_000_000;
/// The groups of a scene: `TOP` below `apps` (3), three below that.
const TOP: u16 = 10;
const A: u16 = 11;
const B: u16 = 12;
const C: u16 = 13;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Away,
    Ready,
    Runs(usize),
}

struct Thread {
    group: u16,
    state: State,
    /// When it got a processor last (`prio::turn`).
    turn: u64,
    used: u64,
    since: u64,
    /// Computes this long, then sleeps that long (ms); how much it had, or when it wakes.
    naps: Option<(u64, u64, u64)>,
}

struct Machine {
    threads: Vec<Thread>,
    picks: Vec<u64>,
    turns: u64,
    now: u64,
    /// `share.rs` keeps its numbers in statics: one scene at a time.
    _one: MutexGuard<'static, ()>,
}

impl Machine {
    fn new(processors: usize) -> Machine {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        create(TOP, 3);
        for g in [A, B, C] {
            create(g, TOP);
        }
        Machine {
            threads: Vec::new(),
            picks: vec![0; processors],
            turns: 0,
            now: crate::arch::rdtsc() / MS + 1,
            _one,
        }
    }

    /// `n` threads that only compute, in `group`; their numbers.
    fn busy(&mut self, group: u16, n: usize) -> Vec<usize> {
        let from = self.threads.len();
        for _ in 0..n {
            self.turns += 1;
            self.threads.push(Thread {
                group,
                state: State::Ready,
                turn: self.turns,
                used: 0,
                since: 0,
                naps: None,
            });
        }
        (from..from + n).collect()
    }

    fn leave(&mut self, threads: &[usize]) {
        for &i in threads {
            self.book(i);
            self.threads[i].state = State::Away;
        }
    }

    fn come(&mut self, threads: &[usize]) {
        for &i in threads {
            self.threads[i].state = State::Ready;
        }
    }

    /// `Proc::booked`: the time since the last booking.
    fn book(&mut self, i: usize) {
        let t = &mut self.threads[i];
        if let State::Runs(_) = t.state {
            let ran = self.now * MS - t.since;
            t.since += ran;
            t.used += ran;
            share::ran(t.group, 1, ran);
        }
    }

    /// `proc::run_one`: the scheduler of `processor` picks a thread.
    fn pick(&mut self, processor: usize) {
        let look = share::look();
        for t in self.threads.iter().filter(|t| t.state != State::Away) {
            if !share::stands_still(t.group) {
                share::present(t.group, 1, t.state == State::Ready, look);
            }
        }
        share::arrive(look);
        let fair = self.picks[processor].is_multiple_of(16);
        self.picks[processor] += 1;
        let class = if fair { 0 } else { 1 };
        let ahead = |a: &Thread, b: &Thread| {
            let by_group = share::order(a.group, b.group, class, look);
            by_group.then(a.turn.cmp(&b.turn)).is_lt()
        };
        let mut first: Option<usize> = None;
        for (i, t) in self.threads.iter().enumerate() {
            let can = t.state == State::Ready && !share::stands_still(t.group);
            if can && first.is_none_or(|f| ahead(t, &self.threads[f])) {
                first = Some(i);
            }
        }
        if let Some(i) = first {
            self.turns += 1;
            let t = &mut self.threads[i];
            (t.turn, t.state, t.since) = (self.turns, State::Runs(processor), self.now * MS);
        }
    }

    /// Wakes and puts to sleep who computes only now and then.
    fn naps(&mut self) {
        for i in 0..self.threads.len() {
            let t = &self.threads[i];
            let Some((work, sleep, mark)) = t.naps else { continue };
            match t.state {
                State::Away if self.now >= mark => {
                    self.threads[i].naps = Some((work, sleep, t.used));
                    self.threads[i].state = State::Ready;
                }
                State::Runs(_) if t.used + self.now * MS - t.since >= mark + work * MS => {
                    self.leave(&[i]);
                    self.threads[i].naps = Some((work, sleep, self.now + sleep));
                }
                _ => {}
            }
        }
    }

    /// `proc::on_timer` of every processor, once a millisecond: books every 10 ms, slices of 20.
    fn run(&mut self, ms: u64) {
        for _ in 0..ms {
            self.now += 1;
            crate::arch::set_rdtsc(self.now * MS);
            self.naps();
            for p in 0..self.picks.len() {
                let runs = self.threads.iter().position(|t| t.state == State::Runs(p));
                if let (Some(i), true) = (runs, self.now.is_multiple_of(10)) {
                    self.book(i);
                    let waits =
                        |t: &Thread| t.state == State::Ready && !share::stands_still(t.group);
                    let others = self.threads.iter().any(waits);
                    let over = share::stands_still(self.threads[i].group);
                    if over || self.now.is_multiple_of(20) && others {
                        self.threads[i].state = State::Ready;
                        self.pick(p);
                    }
                } else if runs.is_none() {
                    self.pick(p);
                }
            }
        }
    }

    /// Processor time of each of `groups` in the next `ms` (ms).
    fn measure<const N: usize>(&mut self, ms: u64, groups: [u16; N]) -> [u64; N] {
        let used = |m: &mut Machine, g: u16| {
            (0..m.threads.len()).for_each(|i| m.book(i));
            let of = m.threads.iter().filter(|t| t.group == g);
            of.map(|t| t.used).sum::<u64>() / MS
        };
        let before = groups.map(|g| used(self, g));
        self.run(ms);
        let mut out = groups.map(|g| used(self, g));
        out.iter_mut().zip(before).for_each(|(o, b)| *o -= b);
        out
    }
}

/// As `grenztest` asks for equal shares.
fn alike(a: u64, b: u64) -> bool {
    a * 100 > b * 65 && b * 100 > a * 65
}

#[test]
fn time_goes_by_weight_however_many_processes_a_group_has() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        m.busy(A, n);
        m.busy(B, 3 * n);
        m.run(50);
        let [a, b] = m.measure(2000, [A, B]);
        assert!(alike(a, b), "{n} processors: {a} {b}");
        share::set_weight(B, 300).unwrap();
        m.busy(A, 3 * n);
        let [a, b] = m.measure(2000, [A, B]);
        let three = b * 10 > a * 22 && b * 10 < a * 42;
        assert!(three && a + b >= 1990 * n as u64, "{n} processors, 100 to 300: {a} {b}");
    }
}

#[test]
fn who_had_the_machine_alone_pays_nothing_for_it() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        let (a, b) = (m.busy(A, n), m.busy(B, 3 * n));
        m.run(1000);
        m.leave(&b);
        m.run(1500);
        m.come(&b[..n]);
        m.run(20);
        let got = m.measure(1000, [A, B]);
        assert!(alike(got[0], got[1]), "{n} processors: {got:?}");
        // the same when it was away for a moment and the other one was there first
        m.leave(&b);
        m.run(1500);
        m.leave(&a);
        m.come(&b[..n]);
        m.run(20);
        m.come(&a);
        let got = m.measure(1000, [A, B]);
        assert!(alike(got[0], got[1]), "{n} processors, came back: {got:?}");
    }
}

#[test]
fn nobody_waits_for_ever_and_a_short_sleeper_is_served() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        share::set_weight(A, 1).unwrap();
        share::set_weight(B, 10_000).unwrap();
        m.busy(A, 2);
        let b = m.busy(B, 2 * n);
        let got = m.measure(2000, [A, B]);
        assert!(got[0] > 0 && got[1] > got[0] * 5, "{n} processors: {got:?}");
        m.leave(&b);
        share::set_weight(A, 100).unwrap();
        share::set_weight(B, 100).unwrap();
        m.busy(A, 4 * n);
        // 2 ms of work, 18 ms of sleep: it goes first whenever it wakes, at the end of a slice
        let i = m.busy(B, 1)[0];
        m.threads[i].naps = Some((2, 18, 0));
        let got = m.measure(4000, [A, B]);
        assert!(got[1] >= 180, "{n} processors: {got:?}");
    }
}

#[test]
fn a_bound_holds_for_all_processors_together_and_ends_at_once() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        share::set_max(A, 20_000, 100_000).unwrap();
        m.busy(A, n + 1);
        m.busy(B, 1);
        let [a, b] = m.measure(3000, [A, B]);
        assert!(a > 500 && a < 700 && b > 1800, "{n} processors, 20 %: {a} {b}");
        share::set_max(A, NO_LIMIT, 100_000).unwrap();
        let [a, _] = m.measure(1000, [A, B]);
        assert!(a > 350, "{n} processors, taken off: {a}");
    }
}

#[test]
fn a_bound_on_the_group_above_leaves_the_weights_below_as_they_are() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        share::set_max(TOP, 50_000, 100_000).unwrap();
        m.busy(A, n + 1);
        m.busy(B, 1);
        m.run(300);
        let [a, b] = m.measure(3000, [A, B]);
        // half of the common time, or all that one processor has of it: a period stopped is nothing it missed
        let part = 1500 / n.max(2) as u64;
        let whole = a + b > 1400 && a + b < 1600;
        assert!(whole && b * 100 > part * 85, "{n} processors: {a} {b} of {part}");
        share::set_max(TOP, NO_LIMIT, 100_000).unwrap();
    }
}

#[test]
fn the_members_of_a_group_stand_beside_its_groups_like_one_of_them() {
    for n in [1, 2, 4] {
        let mut m = Machine::new(n);
        m.busy(TOP, 2 * n);
        m.busy(A, 4 * n);
        m.busy(C, 2 * n);
        let [t, a, c] = m.measure(3000, [TOP, A, C]);
        assert!(alike(t, a) && alike(a, c) && alike(t, c), "{n} processors: {t} {a} {c}");
    }
}
