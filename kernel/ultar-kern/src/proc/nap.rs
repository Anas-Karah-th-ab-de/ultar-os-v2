//! When a core sleeps although threads are ready, and who wakes it.
//!
//! A ready thread that needs its address space's mark (`paging/mark.rs`, `Proc::needs_turn`) while another core
//! holds it cannot run here yet. A core that found only such threads used to spin until the mark came back; with a
//! program of a hundred threads that are all woken together, every other core of the machine
//! turned in the scheduler for ever, each taking the process lock ten thousand times a second.
//! Now it looks a few more times – the holder is mostly done within microseconds – and then
//! sleeps like an idle core. The address space remembers that a core wanted it; the core that gives
//! the mark back and does not run that address space's next thread itself wakes one sleeping core.
//!
//! No wake-up is lost: the sleeper counts as napping before it looks at [`RELEASES`] a last time
//! with interrupts off, and the releasing core counts the release before it looks for a napping
//! core (both with a full barrier). A wake-up sent in between is pending and ends the `hlt` at once.
//!
//! The same holds for events (`waitkey`): a blocked thread goes on when a wake pass finds that
//! what it waits for moved, and a pass runs when a core comes through the scheduler. With every
//! core asleep that was the next timer tick, up to 10 ms later. Now a core that reported an
//! event ([`event`]) and goes back to user code without coming through the scheduler wakes one
//! sleeping core ([`to_user`]); that core runs the pass and the thread, or sleeps again. A core
//! that blocks its thread right after the event (a call and the wait for its answer) runs the
//! pass itself and wakes nobody. One core at a time: while a woken core is on its way to its
//! look, further events wake nobody – its pass sees them all. A sleeper compares the events with
//! what its last look saw ([`EVENTS_SEEN`]) the way it compares the releases.
//!
//! A device (GPU, NPU, input, a thawed group: `apic::wake_waiters`) wakes one sleeping core
//! the same way ([`device`]): the sleeper also compares [`DEV_GEN`] with what its last look saw,
//! so a device event that comes between its look and its `hlt` either is seen there or finds the
//! core counted as napping and wakes it.
//!
//! And a core that resumes a thread while another thread of a different address space could run
//! too wakes a sleeping core for that one ([`picked`]): ready threads do not wait for a tick
//! while cores sleep.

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
/// [`crate::waitkey::any`] when each core began its last look: its wake pass saw every event
/// reported before.
static EVENTS_SEEN: [AtomicU64; MAXCPU] = [const { AtomicU64::new(0) }; MAXCPU];
/// A core was woken for an event and has not begun a look since: it will see every event
/// reported until then.
static KICKED: AtomicBool = AtomicBool::new(false);
/// An event was reported on this core since its last look: a wake pass is due.
static PENDING: [AtomicBool; MAXCPU] = [const { AtomicBool::new(false) }; MAXCPU];
/// Device events (`apic::wake_waiters`) since the start, and the count when each core began its
/// last look.
static DEV_GEN: AtomicU64 = AtomicU64::new(0);
static DEV_SEEN: [AtomicU64; MAXCPU] = [const { AtomicU64::new(0) }; MAXCPU];
/// Cores in `hlt` of the scheduler (one bit per core) and their local APIC number + 1.
static NAPPING: AtomicU64 = AtomicU64::new(0);
static APIC: [AtomicU32; MAXCPU] = [const { AtomicU32::new(0) }; MAXCPU];

/// Counters since the start: wake passes, vain looks, sleeps after them, cores woken for a mark,
/// sleeps of the scheduler in all and their time stamp ticks, cores woken for an event, cores
/// woken for a ready thread, cores woken for a device, device events that woke nobody (this
/// core looks itself, or none sleeps).
static STAT: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];
const PASSES: usize = 0;
const VAIN: usize = 1;
const NAPS: usize = 2;
const WOKEN: usize = 3;
const HALTS: usize = 4;
const SLEPT: usize = 5;
/// Sleeps in the deep C-state (MWAIT) among [`HALTS`].
const DEEP_NAPS: usize = 10;
const KICKS: usize = 6;
const SPARE: usize = 7;
const DEVICE: usize = 8;
const DEVICE_NONE: usize = 9;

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
    // (cleared before the events are read: an event reported after this wakes a core again, one
    // reported before is in what this core reads now)
    PENDING[c].store(false, Ordering::SeqCst);
    KICKED.store(false, Ordering::SeqCst);
    EVENTS_SEEN[c].store(crate::waitkey::any(), Ordering::SeqCst);
    DEV_SEEN[c].store(DEV_GEN.load(Ordering::SeqCst), Ordering::SeqCst);
}

/// A device finished something that threads blocked in the scheduler wait for
/// (`apic::wake_waiters`): wakes at most one sleeping core, which runs the wake pass. Call with
/// interrupts off.
///
/// No wake-up is lost: the event is counted ([`DEV_GEN`], a locked add) before [`NAPPING`] is
/// read, and a sleeper sets its bit in [`NAPPING`] before it compares [`DEV_GEN`] with its last
/// look ([`halt`]) – both sequentially consistent, so at least one of the two sees the other.
/// Two events at once that find one sleeper wake it once; its look comes after its wake-up and
/// so after the first event; the second one either is seen by that look or, if the core goes to
/// sleep again before, by the comparison in [`halt`] (same argument).
pub fn device() {
    DEV_GEN.fetch_add(1, Ordering::SeqCst);
    // this core sleeps in the scheduler and an interrupt handler runs in its `hlt`: after the
    // handler it returns to the scheduler and looks itself (its bit is set only between the
    // `cli` before `halt` and the end of `halt`; within that only `hlt` lets interrupts in)
    if NAPPING.load(Ordering::SeqCst) & (1u64 << cpu()) != 0 || !wake_one(DEVICE) {
        count(DEVICE_NONE, 1);
    }
}

/// Whether the ready thread `p` must wait because another core works in its address space
/// inside the kernel, and `p` needs that turn. The address space then remembers that a core wanted it.
pub(super) fn blocked(p: &Proc) -> bool {
    let waits = p.needs_turn() && p.g.space.as_ref().is_some_and(crate::paging::mark::wait_for);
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

/// This core resumes `ps[i]`; interrupts are off. Siblings that are ready too and need the mark follow
/// when it comes back, and an address space this core gave back for another thread's sake gets a core
/// of its own.
pub(super) fn picked(ps: &[Box<Proc>], i: usize) {
    let c = cpu();
    VAIN_RUN[c].store(0, Ordering::Relaxed);
    let space = |p: &Proc| p.g.space.as_ref().map(|s| Arc::as_ptr(s) as usize).unwrap_or(0);
    let mine = space(&ps[i]);
    if let Some(sp) = ps[i].g.space.as_ref().filter(|s| s.is_multi()) {
        if ps.iter().enumerate().any(|(k, p)| k != i && p.state == State::Ready && !p.on_cpu && space(p) == mine && p.needs_turn()) {
            crate::paging::mark::want(sp);
        }
    }
    let owed = OWED[c].swap(0, Ordering::Relaxed);
    if owed != 0 && owed != mine {
        released();
    }
    // another thread could run right now and a core sleeps: that core takes it (one that needs this address space for
    // itself follows when its mark comes back, see above)
    if NAPPING.load(Ordering::SeqCst) != 0 {
        let stands = |p: &Proc| p.needs_turn() && (space(p) == mine || p.g.space.as_ref().is_some_and(|s| s.mark_taken()));
        let spare = |p: &Proc| p.state == State::Ready && !p.on_cpu && !crate::groups::share::stands_still(p.g.res) && !stands(p);
        if ps.iter().enumerate().any(|(k, p)| k != i && spare(p)) {
            wake_one(SPARE);
        }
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
    wake_one(WOKEN);
}

/// An event was reported on this core (`waitkey::Key::changed`, the generations moved already):
/// a wake pass is due. The core runs it itself if it comes through the scheduler next ([`look`]);
/// if it goes back to user code instead, it wakes a sleeping core for it ([`to_user`]). Only
/// notes that – no lock, callable under any lock and from interrupt handlers.
pub fn event() {
    PENDING[cpu()].store(true, Ordering::SeqCst);
}

/// Right before this core runs user code again (interrupts are off): if it reported an event
/// since its last look, one sleeping core looks now whether a thread may go on.
pub fn to_user() {
    let c = cpu();
    if !PENDING[c].load(Ordering::Relaxed) || !PENDING[c].swap(false, Ordering::SeqCst) {
        return;
    }
    if NAPPING.load(Ordering::SeqCst) == 0 || KICKED.swap(true, Ordering::SeqCst) {
        return;
    }
    if !wake_one(KICKS) {
        // (the sleepers woke by themselves; each compares the events before it sleeps again)
        KICKED.store(false, Ordering::SeqCst);
    }
}

/// Wakes one sleeping core other than this one and counts it as `stat`; `false`: none sleeps.
/// Call with interrupts off (the wake-up is two register writes).
fn wake_one(stat: usize) -> bool {
    let mut naps = NAPPING.load(Ordering::SeqCst) & !(1u64 << cpu());
    while naps != 0 {
        let k = naps.trailing_zeros() as usize;
        naps &= naps - 1;
        let apic = APIC[k % MAXCPU].load(Ordering::Relaxed);
        // (the core that takes the bit sends the wake-up: two releases wake two cores)
        if apic != 0 && NAPPING.fetch_and(!(1u64 << k), Ordering::SeqCst) & 1u64 << k != 0 {
            count(stat, 1);
            crate::apic::send_wake(apic - 1);
            return true;
        }
    }
    false
}

/// No MWAIT: cores sleep with `hlt` (C1).
const NO_MWAIT: u32 = u32::MAX;
/// MWAIT hint of the deepest C-state the processor offers ([`choose_sleep`]), or [`NO_MWAIT`].
static DEEP: AtomicU32 = AtomicU32::new(NO_MWAIT);

/// One cache line per core for MONITOR that nobody writes: a watched line that other cores write
/// (like [`NAPPING`]) would end every MWAIT at once and keep the cores awake.
#[repr(align(64))]
struct Line(#[allow(dead_code)] u64);
static WATCH: [Line; MAXCPU] = [const { Line(0) }; MAXCPU];

/// How an idle core sleeps, chosen once at the start. With `hlt` alone a core never goes below C1:
/// sixteen idle cores drew about 40 W, the package ran into its power limit and the power unit gave
/// the NPU at most 1066 MHz instead of 1600 (Beelink, 14.12.2026: Whisper 0.50 instead of 0.36 s;
/// with MWAIT the package draws 26 W at rest and Whisper takes 0.36 s, as under Ubuntu).
/// The deepest C-state of CPUID leaf 5 is used when the processor offers MONITOR/MWAIT, lets an
/// interrupt end MWAIT with interrupts off (leaf 5 ECX bits 0 and 1) and its local APIC timer
/// runs on in deep C-states (ARAT, leaf 6 EAX bit 2 – the scheduler's tick comes from it). A
/// virtual machine usually reports none of this and keeps `hlt`. Returns the hint for the report.
pub fn choose_sleep() -> Option<u32> {
    use core::arch::x86_64::__cpuid;
    // the leaves are read only below the reported maximum
    let (max, l1) = (__cpuid(0).eax, __cpuid(1).ecx);
    if max < 6 || l1 & (1 << 3) == 0 {
        return None;
    }
    let (l5, arat) = (__cpuid(5), __cpuid(6).eax & (1 << 2) != 0);
    if l5.ecx & 0b11 != 0b11 || !arat {
        return None;
    }
    // EDX: four bits per C-state with the number of its MWAIT sub-states; hint = (C-state - 1) << 4
    let n = (1..8u32).rev().find(|n| (l5.edx >> (4 * n)) & 0xF != 0)?;
    let hint = (n - 1) << 4;
    DEEP.store(hint, Ordering::Relaxed);
    Some(hint)
}

/// The MWAIT hint idle cores use, if any (for the report).
pub fn deep_hint() -> Option<u32> {
    Some(DEEP.load(Ordering::Relaxed)).filter(|&h| h != NO_MWAIT)
}

/// Sleeps until the next interrupt – unless a wanted mark came back or an event or device event
/// was reported since this core's last look. `short`: a thread waits for a device and the fast
/// timer runs – the core stays in C1 (`hlt`), a deep C-state would only add its exit time.
/// Interrupts are off on entry and on afterwards.
pub(super) fn halt(short: bool) {
    let c = cpu();
    if APIC[c].load(Ordering::Relaxed) == 0 {
        APIC[c].store(crate::apic::id() + 1, Ordering::Relaxed);
    }
    NAPPING.fetch_or(1u64 << c, Ordering::SeqCst);
    if RELEASES.load(Ordering::SeqCst) == LOOK_SEQ[c].load(Ordering::Relaxed) && crate::waitkey::any() == EVENTS_SEEN[c].load(Ordering::SeqCst)
        && DEV_GEN.load(Ordering::SeqCst) == DEV_SEEN[c].load(Ordering::Relaxed)
    {
        let t = crate::arch::rdtsc();
        let deep = DEEP.load(Ordering::Relaxed);
        if short || deep == NO_MWAIT {
            // SAFETY: `sti; hlt` in one step – an interrupt that arrived since the look above is
            // pending and ends the halt at once; no memory is touched.
            unsafe { core::arch::asm!("sti; hlt") };
        } else {
            let watch = core::ptr::addr_of!(WATCH[c]) as u64;
            // SAFETY: MONITOR on a static of the kernel (only watched, not written); MWAIT with
            // ECX bit 0 ends on an interrupt although interrupts are still off, so one that arrived
            // since the look above ends it at once, as with `sti; hlt`; `sti` then lets it in.
            unsafe {
                core::arch::asm!("monitor", in("rax") watch, in("ecx") 0, in("edx") 0, options(nostack));
                core::arch::asm!("mwait", in("eax") deep, in("ecx") 1, options(nostack));
                core::arch::asm!("sti", options(nostack));
            }
            count(DEEP_NAPS, 1);
        }
        count(SLEPT, crate::arch::rdtsc().wrapping_sub(t));
        count(HALTS, 1);
    } else {
        // SAFETY: lets interrupts in again as the caller expects; no memory is touched.
        unsafe { core::arch::asm!("sti") };
    }
    NAPPING.fetch_and(!(1u64 << c), Ordering::SeqCst);
}

/// One line for `/proc/ultar/zeitplan`: the counters since the start (read twice, the
/// difference tells what a quiet machine does) and the sleeping time of all cores together. The last one,
/// `takt_pause_us`, is no counter: [`super::between::longest`].
pub fn text() -> alloc::string::String {
    let s = |i: usize| STAT[i].load(Ordering::Relaxed);
    alloc::format!(
        "planer laufzeit_ms {} weckdurchlaeufe {} marke_vergeblich {} marke_schlaf {} marke_geweckt {} ereignis_geweckt {} bereit_geweckt {} geraet_geweckt {} geraet_ohne {} leitung_geweckt {} weck_ipi {} schlaf {} tiefschlaf {} schlaf_ms {} generation {} strom_durch {} strom_gehalten {} takt_pause_us{}\n",
        crate::arch::uptime_ms(),
        s(PASSES),
        s(VAIN),
        s(NAPS),
        s(WOKEN),
        s(KICKS),
        s(SPARE),
        s(DEVICE),
        s(DEVICE_NONE),
        crate::irqwait::line_wakes(),
        crate::apic::wake_ipis(),
        s(HALTS),
        s(DEEP_NAPS),
        crate::acct::ns(s(SLEPT)) / 1_000_000,
        crate::waitkey::any(),
        crate::socket::paced().0,
        crate::socket::paced().1,
        super::between::longest()
    )
}
