//! When a core sleeps although threads are ready, and who wakes it.
//!
//! A ready thread whose address space's mark (`paging/mark.rs`) another core holds cannot run
//! here yet. A core that found only such threads used to spin until the mark came back; with a
//! program of a hundred threads that are all woken together, every other core of the machine
//! turned in the scheduler for ever, each taking the process lock ten thousand times a second.
//! Now it looks a few more times – the holder is mostly done within microseconds – and then
//! sleeps like an idle core. The address space remembers that a core wanted it; the core that gives
//! the mark back and does not run that address space's next thread itself wakes one sleeping core.
//!
//! No wake-up is lost: the sleeper counts as napping before it looks at [`RELEASES`] a last time
//! with interrupts off, and the releasing core counts the release before it looks for a napping
//! core (both with a full barrier). A wake-up sent in between is pending and ends the `hlt` at once.

use super::{Proc, State};
use alloc::boxed::Box;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

const MAXCPU: usize = crate::arch::MAXCPU;
/// Looks in a row that found only threads behind a held mark before the core sleeps.
const VAIN_LOOKS: u32 = 3;
/// `pause` steps between two such looks (some tens of microseconds, without the process lock).
const VAIN_PAUSES: u32 = 256;

/// Marks given back that a core waited for; a sleeper compares with what its last look saw.
static RELEASES: AtomicU64 = AtomicU64::new(0);
/// [`RELEASES`] when each core began its last look for a thread.
static LOOK_SEQ: [AtomicU64; MAXCPU] = [const { AtomicU64::new(0) }; MAXCPU];
/// The last look of each core passed a ready thread behind a held mark.
static SAW: [AtomicBool; MAXCPU] = [const { AtomicBool::new(false) }; MAXCPU];
/// Such looks in a row without running a thread.
static VAIN_RUN: [AtomicU32; MAXCPU] = [const { AtomicU32::new(0) }; MAXCPU];
/// The address space a core gave back from the scheduler while another core wanted it (0: none).
static OWED: [AtomicUsize; MAXCPU] = [const { AtomicUsize::new(0) }; MAXCPU];
/// Cores in `hlt` of the scheduler (one bit per core) and their local APIC number + 1.
static NAPPING: AtomicU64 = AtomicU64::new(0);
static APIC: [AtomicU32; MAXCPU] = [const { AtomicU32::new(0) }; MAXCPU];

/// Counters since the start: wake passes, vain looks, sleeps after them, cores woken for a mark,
/// sleeps of the scheduler in all and their time stamp ticks.
static STAT: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
const PASSES: usize = 0;
const VAIN: usize = 1;
const NAPS: usize = 2;
const WOKEN: usize = 3;
const HALTS: usize = 4;
const SLEPT: usize = 5;

fn count(i: usize, n: u64) {
    STAT[i].fetch_add(n, Ordering::Relaxed);
}

fn cpu() -> usize {
    crate::percpu::id() % MAXCPU
}

/// Whether a core looks again after `run` vain looks in a row (else it sleeps).
fn again(run: u32) -> bool {
    run < VAIN_LOOKS
}

/// A wake pass over the blocked threads ran (`proc::wake`).
pub(super) fn pass() {
    count(PASSES, 1);
}

/// This core begins to look for a thread to run.
pub(super) fn look() {
    let c = cpu();
    LOOK_SEQ[c].store(RELEASES.load(Ordering::SeqCst), Ordering::Relaxed);
    SAW[c].store(false, Ordering::Relaxed);
}

/// Whether the ready thread `p` must wait because another core works in its address space
/// inside the kernel. The address space then remembers that a core wanted it.
pub(super) fn blocked(p: &Proc) -> bool {
    let waits = p.g.space.as_ref().is_some_and(crate::paging::mark::wait_for);
    if waits {
        SAW[cpu()].store(true, Ordering::Relaxed);
    }
    waits
}

/// The look found no thread to run (`raced`: another core took the last mark first). `true`:
/// look again – this waited a moment; `false`: nothing to do for this core, it may sleep.
pub(super) fn vain(raced: bool) -> bool {
    let c = cpu();
    if !raced && !SAW[c].load(Ordering::Relaxed) {
        return false;
    }
    count(VAIN, 1);
    if !again(VAIN_RUN[c].fetch_add(1, Ordering::Relaxed)) {
        count(NAPS, 1);
        return false;
    }
    (0..VAIN_PAUSES).for_each(|_| crate::arch::pause());
    true
}

/// This core resumes `ps[i]` and holds its mark; interrupts are off. Siblings that are ready
/// too follow when the mark comes back, and an address space this core gave back for another
/// thread's sake gets a core of its own.
pub(super) fn picked(ps: &[Box<Proc>], i: usize) {
    let c = cpu();
    VAIN_RUN[c].store(0, Ordering::Relaxed);
    let space = |p: &Proc| p.g.space.as_ref().map(|s| Arc::as_ptr(s) as usize).unwrap_or(0);
    let mine = space(&ps[i]);
    if let Some(sp) = ps[i].g.space.as_ref().filter(|s| s.is_multi()) {
        if ps.iter().enumerate().any(|(k, p)| k != i && p.state == State::Ready && !p.on_cpu && space(p) == mine) {
            crate::paging::mark::want(sp);
        }
    }
    let owed = OWED[c].swap(0, Ordering::Relaxed);
    if owed != 0 && owed != mine {
        released();
    }
}

/// This core gave the mark of address space `space` back inside the scheduler while another
/// core wanted it: if its next thread is of another address space, a sleeping core is woken.
pub fn owe(space: usize) {
    OWED[cpu()].store(space, Ordering::Relaxed);
}

/// A mark that a core wanted is free and this core does not go on in that address space: wakes
/// one sleeping core to look. Call with interrupts off (the wake-up is two register writes).
pub fn released() {
    RELEASES.fetch_add(1, Ordering::SeqCst);
    let mut naps = NAPPING.load(Ordering::SeqCst) & !(1u64 << cpu());
    while naps != 0 {
        let k = naps.trailing_zeros() as usize;
        naps &= naps - 1;
        let apic = APIC[k % MAXCPU].load(Ordering::Relaxed);
        // (the core that takes the bit sends the wake-up: two releases wake two cores)
        if apic != 0 && NAPPING.fetch_and(!(1u64 << k), Ordering::SeqCst) & 1u64 << k != 0 {
            count(WOKEN, 1);
            crate::apic::icr(apic - 1, crate::trap::VEC_WAKE as u32 | 1 << 14);
            return;
        }
    }
}

/// Sleeps until the next interrupt – unless a wanted mark came back since this core's last look.
/// Interrupts are off on entry and on afterwards.
pub(super) fn halt() {
    let c = cpu();
    if APIC[c].load(Ordering::Relaxed) == 0 {
        APIC[c].store(crate::apic::id() + 1, Ordering::Relaxed);
    }
    NAPPING.fetch_or(1u64 << c, Ordering::SeqCst);
    if RELEASES.load(Ordering::SeqCst) == LOOK_SEQ[c].load(Ordering::Relaxed) {
        let t = crate::arch::rdtsc();
        // SAFETY: `sti; hlt` in one step – an interrupt that arrived since the look above is
        // pending and ends the halt at once; no memory is touched.
        unsafe { core::arch::asm!("sti; hlt") };
        count(SLEPT, crate::arch::rdtsc().wrapping_sub(t));
        count(HALTS, 1);
    } else {
        // SAFETY: lets interrupts in again as the caller expects; no memory is touched.
        unsafe { core::arch::asm!("sti") };
    }
    NAPPING.fetch_and(!(1u64 << c), Ordering::SeqCst);
}

/// One line for `/proc/ultar/zeitplan`: the counters since the start (read twice, the
/// difference tells what a quiet machine does) and the sleeping time of all cores together.
pub fn text() -> alloc::string::String {
    let s = |i: usize| STAT[i].load(Ordering::Relaxed);
    alloc::format!(
        "planer laufzeit_ms {} weckdurchlaeufe {} marke_vergeblich {} marke_schlaf {} marke_geweckt {} schlaf {} schlaf_ms {} generation {} strom_durch {} strom_gehalten {}\n",
        crate::arch::uptime_ms(),
        s(PASSES),
        s(VAIN),
        s(NAPS),
        s(WOKEN),
        s(HALTS),
        crate::acct::ns(s(SLEPT)) / 1_000_000,
        crate::waitkey::any(),
        crate::socket::paced().0,
        crate::socket::paced().1
    )
}
