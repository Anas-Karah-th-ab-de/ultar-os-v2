//! Time on the processor, time waiting for one, and wake-ups per process (`/proc/<pid>/stat`, `/proc/<pid>/schedstat`,
//! `/proc/ultar/rechenzeit`, `getrusage`, the CPU clocks), and what it had the disks move
//! (`/proc/<pid>/io`): what tells which program keeps the machine busy. Time is counted in ticks of
//! the time stamp counter, turned into time when read.

use core::sync::atomic::{AtomicU64, Ordering};

/// Counters of one thread group.
#[derive(Default, Clone, Copy)]
pub struct Acct {
    /// time stamp ticks on a processor (user and kernel code)
    pub run: u64,
    /// the part of it inside the kernel
    pub sys: u64,
    /// times a thread was put on a processor
    pub runs: u64,
    /// times a thread gave the processor up to wait for something (and was woken later)
    pub waits: u64,
    /// time stamp ticks its threads were ready but waited for a processor (from becoming ready
    /// – woken, preempted, created – until a processor took them; `Proc::ready_at`)
    pub delay: u64,
    /// most memory in use at once (KiB, resident pages), as far as seen when a thread left a
    /// processor and when the process ended (`ru_maxrss`)
    pub maxrss: u64,
    /// bytes read from and written to the disks for it (`diskstat.rs`)
    pub io: [u64; 2],
}

impl Acct {
    /// Adds the counters of an ended child (its own and what it took over from its children).
    pub fn add(&mut self, o: &Acct) {
        self.run += o.run;
        self.sys += o.sys;
        self.runs += o.runs;
        self.waits += o.waits;
        self.delay += o.delay;
        // (Linux: the children's largest, not their sum)
        self.maxrss = self.maxrss.max(o.maxrss);
        self.moved(o.io);
    }
    fn moved(&mut self, io: [u64; 2]) {
        self.io[0] += io[0];
        self.io[1] += io[1];
    }
    /// Nanoseconds in user code, in the kernel.
    pub fn times(&self) -> (u64, u64) {
        (ns(self.run.saturating_sub(self.sys)), ns(self.sys))
    }
}

/// A thread of process `g` was on a processor for `ran` ticks, `sys` of them inside the kernel:
/// booked to the process and to its resource group (`cpu.stat`).
pub fn book(g: &mut crate::proc::Group, ran: u64, sys: u64) {
    g.acct.0.run += ran;
    g.acct.0.sys += sys;
    note_rss(g);
    crate::groups::cpu_ran(g.res, ran, sys);
    let io = [&core().io[0], &core().io[1]].map(|bytes| bytes.swap(0, Ordering::Relaxed));
    if io != [0; 2] {
        g.acct.0.moved(io);
        crate::groups::disk_moved(g.res, io);
    }
}

/// The running thread had a disk read (`way` 0) or write (1) `bytes`: they are booked with its time.
pub fn disk(way: usize, bytes: u64) {
    core().io[way].fetch_add(bytes, Ordering::Relaxed);
}

/// Notes the memory the process `g` has in use now for its largest so far (`Acct::maxrss`).
pub fn note_rss(g: &mut crate::proc::Group) {
    if let Some(s) = g.space.as_ref() {
        let kib = s.resident.load(Ordering::Relaxed) * 4;
        g.acct.0.maxrss = g.acct.0.maxrss.max(kib);
    }
}

/// Time stamp ticks as nanoseconds.
pub fn ns(ticks: u64) -> u64 {
    (ticks as u128 * 1_000_000 / crate::arch::tsc_khz() as u128) as u64
}

struct Core {
    /// when the thread got this processor
    start: AtomicU64,
    /// when it last entered the kernel (0: it is in user code)
    entered: AtomicU64,
    /// kernel ticks since `start`
    sys: AtomicU64,
    /// bytes the disks read and wrote for the thread, not booked yet
    io: [AtomicU64; 2],
}

static CORES: [Core; crate::arch::MAXCPU] = [const { Core { start: AtomicU64::new(0), entered: AtomicU64::new(0), sys: AtomicU64::new(0), io: [const { AtomicU64::new(0) }; 2] } }; crate::arch::MAXCPU];

fn core() -> &'static Core {
    &CORES[crate::percpu::id() % CORES.len()]
}

/// A thread gets this processor (it starts inside the kernel, on the way back to its code).
pub fn on() {
    let (c, now) = (core(), crate::arch::rdtsc());
    c.start.store(now, Ordering::Relaxed);
    c.entered.store(now, Ordering::Relaxed);
    c.sys.store(0, Ordering::Relaxed);
}

/// Entry into the kernel from user code.
pub fn enter() {
    core().entered.store(crate::arch::rdtsc(), Ordering::Relaxed);
}

/// Right before user code runs again.
pub fn leave() {
    let c = core();
    let t = c.entered.swap(0, Ordering::Relaxed);
    if t != 0 {
        c.sys.fetch_add(crate::arch::rdtsc().wrapping_sub(t), Ordering::Relaxed);
    }
}

/// How long the thread on processor `cpu` has been in the kernel (ns); 0: it is in user code, or there is none.
pub fn inside(cpu: usize) -> u64 {
    let t = CORES[cpu % CORES.len()].entered.load(Ordering::Relaxed);
    if t == 0 { 0 } else { ns(crate::arch::rdtsc().saturating_sub(t)) }
}

/// The thread is off this processor: ticks it had it, and the part inside the kernel.
pub fn off() -> (u64, u64) {
    leave();
    let c = core();
    (crate::arch::rdtsc().wrapping_sub(c.start.load(Ordering::Relaxed)), c.sys.load(Ordering::Relaxed))
}

/// The running thread's ticks on this processor since it got it (for the CPU clocks).
/// At a timer tick of a running thread: the time since the last tick (or since it got the
/// processor), to be booked now – a thread that computes without ever leaving its core would
/// otherwise show no processor time to others (`/proc/<pid>/stat`) until it stops.
pub fn lap() -> (u64, u64) {
    let (c, now) = (core(), crate::arch::rdtsc());
    (now.wrapping_sub(c.start.swap(now, Ordering::Relaxed)), c.sys.swap(0, Ordering::Relaxed))
}

pub fn so_far() -> u64 {
    crate::arch::rdtsc().wrapping_sub(core().start.load(Ordering::Relaxed))
}
