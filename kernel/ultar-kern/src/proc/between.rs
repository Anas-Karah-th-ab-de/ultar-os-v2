//! What core 0 owes the rest of the system, and who does it while core 0 is held up.
//!
//! Core 0 reads the keyboard and the pointer and turns the kernel's network: at its tick (`on_timer`) and at every
//! turn of its loop between two programs (`run_all`). A system call runs to its end with interrupts off. One that
//! moves a large file to or from the disk takes up to seconds, and nobody did this work meanwhile; handlers of device
//! interrupts that came during a wait for the disk waited for the end, too. The G1 lost its network while a language
//! model was loaded (24.12.2026).
//!
//! So it is noted when the work was last done ([`DONE`]), and who finds it late does it:
//! - the long call itself, between two pieces, where it holds no lock that the work needs ([`pieces`]);
//! - a core that stands still until a sibling is done in the kernel ([`standing`]);
//! - every other core at its tick, or before it sleeps ([`instead`]). Core 0 may wait for the disk, or for the lock of
//!   the file systems behind somebody who stores a file on a slow stick; what its caller holds then nobody knows, so
//!   it cannot do the work there itself (until 25.12.2026 the pointer and the network stood still until it had the lock).

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Whoever does the work regularly does it at most this often: half a tick, for no tick comes quite evenly.
const HALF_TICK_NS: u64 = 5_000_000;
/// Core 0 is held up: the others do the work when it is as old as one tick.
const TICK_NS: u64 = 9_500_000;
/// Otherwise they leave it to core 0 a little longer: its tick is about to come.
const LATE_NS: u64 = 11_000_000;
/// Core 0 counts as held up once its thread is inside the kernel for this long.
const HELD_UP_NS: u64 = 1_000_000;

/// Core 0 runs programs. Before that the devices are set up, and the kernel's console reads the keyboard itself.
static RUNS: AtomicBool = AtomicBool::new(false);
/// When the work was last done (ns since the start), and by which core.
static DONE: AtomicU64 = AtomicU64::new(0);
static BY: AtomicUsize = AtomicUsize::new(0);
/// The longest time between two of these in each of the last spans of [`SPAN_NS`]: the number of the span in the upper
/// bits (a later one replaces an earlier one), below it the time (µs).
static LONGEST: [AtomicU64; SPANS] = [const { AtomicU64::new(0) }; SPANS];
const SPANS: usize = 8;
const SPAN_NS: u64 = 10_000_000_000;
const SPAN_SHIFT: u32 = 32;

/// The longest time (µs) in which nobody read the input devices and the network, for each of the last spans of ten
/// seconds, the running one first (`/proc/ultar/zeitplan`).
pub fn longest() -> alloc::string::String {
    let now = crate::arch::uptime_ns() / SPAN_NS;
    let of = |span: u64| {
        let l = LONGEST[span as usize % SPANS].load(Ordering::Relaxed);
        if l >> SPAN_SHIFT == span { l & ((1 << SPAN_SHIFT) - 1) } else { 0 }
    };
    (0..SPANS as u64).fold(alloc::string::String::new(), |all, k| all + &alloc::format!(" {}", now.checked_sub(k).map_or(0, of)))
}

/// Whether core 0 runs programs ([`run`]).
pub fn runs() -> bool {
    RUNS.load(Ordering::Relaxed)
}

/// Core 0 begins (`true`) or ends to run programs.
pub(super) fn run(on: bool) {
    DONE.store(crate::arch::uptime_ns(), Ordering::Relaxed);
    RUNS.store(on, Ordering::Relaxed);
}

/// Core 0 did the work in its loop between two programs.
pub(super) fn done() {
    let now = crate::arch::uptime_ns();
    note(DONE.swap(now, Ordering::Relaxed), now);
}

/// This core does the work now, `last` is when it was done before.
fn note(last: u64, now: u64) {
    BY.store(crate::percpu::id(), Ordering::Relaxed);
    if runs() {
        let (span, us) = (now / SPAN_NS, now.saturating_sub(last) / 1000);
        LONGEST[span as usize % SPANS].fetch_max(span << SPAN_SHIFT | us.min(u32::MAX as u64), Ordering::Relaxed);
    }
}

/// Whether the work is due and this core does it: core 0, or the one that did it last, at its next tick; another
/// one when it is late.
fn mine() -> bool {
    let (me, now) = (crate::percpu::id(), crate::arch::uptime_ns());
    let last = DONE.load(Ordering::Relaxed);
    let due = if me == 0 || BY.load(Ordering::Relaxed) == me {
        HALF_TICK_NS
    } else if crate::acct::inside(0) > HELD_UP_NS {
        TICK_NS
    } else {
        LATE_NS
    };
    if me != 0 && !runs() || now.saturating_sub(last) < due {
        return false;
    }
    // (two cores that find it late at once: one of them does it)
    let first = DONE.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok();
    if first {
        note(last, now);
    }
    first
}

/// This core stands still, its interrupts off, until a sibling of the thread that just came into the kernel here is
/// done there (`paging/mark.rs`): it may be storing a large file for half a minute. Called in a loop; `next`: when to
/// look again (ms since the start, 0 at first).
///
/// The work needs nothing of the address space that is waited for: core 0 does the same between two programs, where
/// it has none (`run_all`). Devices are not set up here: that may wait for a disk, too.
pub fn standing(next: &mut u64) {
    let now = crate::arch::uptime_ms();
    if now >= *next && core::mem::replace(next, now + 1) != 0 {
        work(crate::socket::poll_running);
    }
}

/// Between two pieces of a long system call. The caller holds no lock of a device, of the file systems or of the heap
/// (the content or the name of a file is none of these: nothing here looks at files). While the table of processes
/// is taken – perhaps by the caller – nothing is done.
pub fn pieces() {
    work(if crate::percpu::id() == 0 { crate::socket::poll } else { crate::socket::poll_running });
}

/// Core 0's tick, while a program runs on it.
pub(super) fn tick() {
    if mine() {
        return turn(crate::socket::poll);
    }
    // while the pointer moves the ticks come faster (`apic::fast_timer`): those between look at the input alone
    crate::drivers::gen_xhci::irq::timer_pump();
    crate::eingabe::pumpen();
}

/// Another core at its tick, or before it sleeps: it holds no lock, its interrupts are off.
pub(super) fn instead() {
    if crate::percpu::id() != 0 && mine() {
        turn(crate::socket::poll_running);
    }
}

/// What this core owes the rest, with this look at the network.
fn work(network: fn()) {
    if super::PROCS.try_lock().is_none() {
        return;
    }
    // (what is made for others here is not the caller's memory)
    crate::heap::kernel(crate::irqwait::replay);
    if mine() {
        turn(network);
    }
    // events reported here meanwhile are looked at by a core that sleeps, not only after this call
    crate::apic::without_interrupts(super::nap::to_user);
}

fn turn(network: fn()) {
    crate::heap::kernel(|| {
        crate::drivers::gen_xhci::irq::timer_pump();
        crate::eingabe::pumpen();
        network();
        crate::syscall::poll_input();
    });
}
