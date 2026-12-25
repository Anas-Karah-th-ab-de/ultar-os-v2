//! Threads of one address space on several cores at once.
//!
//! In user code they run side by side. In the kernel only one of them is at work at a time: a core
//! takes the address space's *mark* when it enters the kernel from user code (or picks a thread to
//! resume) and gives it back right before user code runs again, or when the thread leaves the
//! processor. Everything the kernel does to one address space – page tables, reserved ranges, the
//! group's state – stays the work of one core at a time, as it was while a group ran on one core only.
//!
//! Who does not get it (OFFEN-PLAN 3.29). One call may store a file for half a minute. A thread that makes a call or
//! touches a missing page meanwhile looks for the mark for [`SPIN_NS`] and then gives its processor up
//! (`proc::step_aside`): it is an ordinary ready thread before its call, passed by the scheduler until the mark is
//! free. An interrupt needs nothing of the address space and goes on without the mark, and so does a thread that is
//! taken off a processor in user code and put on one again ([`join`]).
//!
//! No wake-up is lost: that is the scheduler's, for any ready thread behind a mark ([`wait_for`], `proc/nap.rs`). And nobody
//! waits for ever: who makes one long call after the other would always be back before the scheduler came with the thread
//! that waits. So a mark that somebody wanted for [`PATIENCE_NS`] stays free for the scheduler for a moment when it is
//! given back, and one that a thread waited for stays free for it on its way to its call ([`first`]). And who made a long
//! call while others wanted in lets them go first with all they have, for an eighth of the time it took ([`SHARE`]): a
//! program that touches its pages one after the other would come forward by one page with each long call of its sibling.
//! All of these are only times: if nobody comes, everybody may have the mark again, and nothing hangs.
//!
//! What the mark does not cover is the other cores' cached translations. A page that leaves an
//! address space shared by threads is therefore not freed at once: it waits until every core in user
//! code dropped its translations ([`leave`]), so no thread can reach memory that already belongs
//! to somebody else.

use super::AddrSpace;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Pages waiting for the other cores' flush at most; beyond it the flush is done on the spot.
const LATE_MAX: usize = 4096;
/// Rounds [`AddrSpace::rights_gone`] asks the other cores (each waits some milliseconds at most).
const ASKED: usize = 100;
/// So long an entry looks for the mark before its thread gives the processor up: most calls are over in less time.
pub const SPIN_NS: u64 = 300_000;
/// Who waits in the scheduler for this long goes first: the mark stays free for it when it is given back …
const PATIENCE_NS: u64 = 2_000_000;
/// … for this long: time for a sleeping core to come.
const TURN_NS: u64 = 500_000;
/// The mark stays free for a thread that waited for it: from the way out to its code until it is back with its call.
const WAY_NS: u64 = 50_000;
/// Who held the mark for longer than [`SPIN_NS`] while others wanted it leaves it to them for this part of that time …
const SHARE: u64 = 8;
/// … at most for this long …
const SHARE_MAX_NS: u64 = 2_000_000;
/// … and as long as they need it: calls that follow each other leave smaller gaps than this.
const GAP_NS: u64 = 10_000;
/// The scheduler of any core, in [`Smp::guest`].
const ANY: usize = usize::MAX;
/// Pages given up because no core could be asked and nothing could remember them (`lost`).
static LOST: AtomicU64 = AtomicU64::new(0);

/// Pages of shared address spaces that were never freed (see [`AddrSpace::retire`]); 0 is normal.
pub fn lost() -> u64 {
    LOST.load(Ordering::Relaxed)
}

/// The part of an address space that deals with several cores.
#[derive(Default)]
pub struct Smp {
    /// a core works on this address space inside the kernel
    busy: AtomicBool,
    /// which one it is, while `busy`
    core: AtomicUsize,
    /// more than one task runs in this address space (set once, at the first thread or `vfork`)
    multi: AtomicBool,
    /// another core may hold a translation that the page table no longer grants
    stale: AtomicBool,
    /// a thread of this address space was told to end (`execve` of a sibling): asked at each entry
    gone: AtomicBool,
    /// pages that left the page table and wait for the other cores' flush
    late: spin::Mutex<Vec<u64>>,
    /// a core found a ready thread of this address space while the mark was held (`proc/nap.rs`)
    wanted: AtomicBool,
    /// since when (ns since the start) a ready thread waits for the mark; 0: none, or it was its turn
    since: AtomicU64,
    /// until then the free mark is only for `guest`: a core, or [`ANY`]: the scheduler
    until: AtomicU64,
    guest: AtomicUsize,
    /// when it was taken last, and given back (ns since the start; only with several tasks)
    taken: AtomicU64,
    freed: AtomicU64,
    /// somebody came to the held mark
    crowded: AtomicBool,
}

impl Smp {
    /// Takes the free mark for core `me`; `false`: it is taken, or free for somebody else. `last`: after the others.
    fn take(&self, me: usize, last: bool) -> bool {
        let until = self.until.load(Ordering::Relaxed);
        if until != 0 && self.guest.load(Ordering::Relaxed) != me && crate::arch::uptime_ns() < until {
            return false;
        }
        if last && crate::arch::uptime_ns() < self.freed.load(Ordering::Relaxed) + GAP_NS {
            return false;
        }
        if self.busy.load(Ordering::Relaxed) || self.busy.swap(true, Ordering::Acquire) {
            return false;
        }
        self.has(me);
        if until != 0 {
            self.until.store(0, Ordering::Relaxed);
        }
        true
    }

    /// Somebody who needs the mark found it taken.
    fn come(&self) {
        if !self.crowded.load(Ordering::Relaxed) {
            self.crowded.store(true, Ordering::Relaxed);
        }
    }

    /// Core `me` has the mark from now on.
    fn has(&self, me: usize) {
        self.core.store(me, Ordering::Relaxed);
        if self.multi.load(Ordering::Relaxed) {
            self.taken.store(crate::arch::uptime_ns(), Ordering::Relaxed);
        }
    }

    /// The core of `s` is about to give the mark back: who may have it next. `user`: its thread goes on in user code,
    /// `first`: to the call it waited to make.
    fn next_goes(&self, s: &Slot, user: bool, first: bool) {
        let (now, since) = (crate::arch::uptime_ns(), self.since.load(Ordering::Relaxed));
        self.freed.store(now, Ordering::Relaxed);
        let held = now.saturating_sub(self.taken.load(Ordering::Relaxed));
        if held > SPIN_NS && self.crowded.swap(false, Ordering::Relaxed) {
            s.last.store((held / SHARE).min(SHARE_MAX_NS), Ordering::Relaxed);
        }
        if user && first {
            self.keep_for(crate::percpu::id(), now + WAY_NS);
        } else if user && since != 0 && now.saturating_sub(since) > PATIENCE_NS {
            // (once for each wait: a thread that ended meanwhile costs the others one such moment)
            self.since.store(0, Ordering::Relaxed);
            self.keep_for(ANY, now + TURN_NS);
        }
    }

    /// The mark is about to be free, and only for `guest` until `until`.
    fn keep_for(&self, guest: usize, until: u64) {
        self.guest.store(guest, Ordering::Relaxed);
        self.until.store(until, Ordering::Relaxed);
    }
}

impl AddrSpace {
    /// From now on several tasks run in this address space.
    pub fn set_multi(&self) {
        self.smp.multi.store(true, Ordering::Relaxed);
    }

    /// Whether several tasks run in this address space.
    pub fn is_multi(&self) -> bool {
        self.smp.multi.load(Ordering::Relaxed)
    }

    /// Whether a core works on this address space inside the kernel right now (a look, not a
    /// promise: the scheduler uses it to tell whether a ready thread could run at once).
    pub fn mark_taken(&self) -> bool {
        self.smp.busy.load(Ordering::Relaxed)
    }

    /// Threads of this address space on other cores must end at their next entry into the kernel.
    pub fn set_gone(&self) {
        self.smp.gone.store(true, Ordering::Relaxed);
    }

    /// A translation of this address space lost rights (or its page): the other cores flush before
    /// the next return to user code.
    pub(super) fn went_stale(&self) {
        if self.smp.multi.load(Ordering::Relaxed) {
            self.smp.stale.store(true, Ordering::Relaxed);
        }
    }

    /// Gives the own page `pa` back that just left the page table – at once when only one task runs
    /// here, else after the other cores flushed. (Freed with the last address space that maps it, `cow.rs`.)
    pub(super) fn retire(&self, pa: u64) {
        if !self.smp.multi.load(Ordering::Relaxed) {
            crate::mem::release_page(pa);
            return;
        }
        self.smp.stale.store(true, Ordering::Relaxed);
        if self.smp.late.lock().len() >= LATE_MAX {
            self.settle();
        }
        let mut late = self.smp.late.lock();
        if crate::heap::kernel(|| late.try_reserve(1)).is_ok() {
            late.push(pa);
            return;
        }
        drop(late);
        // no memory to remember the page: the other cores flush now. A page a core may still
        // reach is never handed out again – better lost than shared with a stranger.
        if crate::apic::flush_tlb_others() {
            crate::mem::release_page(pa);
        } else {
            LOST.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Pages of this address space just lost the right to be written (`cow.rs`, `fork`): no core holds a
    /// translation with that right any more when this returns `true`. A core that does not answer is asked
    /// again (a virtual processor can stand still for a while); `false`: one did not for [`ASKED`] rounds.
    pub(super) fn rights_gone(&self) -> bool {
        super::flush_all();
        !self.is_multi() || (0..ASKED).any(|_| crate::apic::flush_tlb_others())
    }

    /// Lets the other cores drop what they cached of this address space, then frees the pages that
    /// waited for it. Also before an object behind a shared mapping is let go. When a core did not
    /// answer in time (it stood still, as a virtual processor can), the pages wait for the next try.
    pub fn settle(&self) {
        if !self.smp.multi.load(Ordering::Relaxed) {
            return;
        }
        if self.smp.stale.swap(false, Ordering::Relaxed) && !crate::apic::flush_tlb_others() {
            self.smp.stale.store(true, Ordering::Relaxed);
            return;
        }
        let pages = core::mem::take(&mut *self.smp.late.lock());
        for pa in pages.iter() {
            crate::mem::release_page(*pa);
        }
        crate::heap::kernel(|| drop(pages));
    }

    /// The address space ends: nobody runs in it any more, the waiting pages go.
    pub(super) fn free_late(&mut self) {
        for pa in core::mem::take(self.smp.late.get_mut()) {
            crate::mem::release_page(pa);
        }
    }
}

/// What one core holds: the address space of the thread it runs, and whether it has the mark.
struct Slot {
    space: UnsafeCell<Option<Arc<AddrSpace>>>,
    held: AtomicBool,
    /// the thread waited for the mark and is on its way to its call ([`first`])
    first: AtomicBool,
    /// it made a long call while others wanted in: they go first now, for so long (ns)
    last: AtomicU64,
}

// SAFETY: a slot is only touched by its own core, with interrupts off or from the scheduler loop,
// whose interrupts never reach it (they do not come from user code).
unsafe impl Sync for Slot {}

static SLOTS: [Slot; crate::arch::MAXCPU] = [const { Slot::empty() }; crate::arch::MAXCPU];

impl Slot {
    const fn empty() -> Slot {
        Slot { space: UnsafeCell::new(None), held: AtomicBool::new(false), first: AtomicBool::new(false), last: AtomicU64::new(0) }
    }
}

fn slot() -> &'static Slot {
    &SLOTS[crate::percpu::id() % SLOTS.len()]
}

/// The scheduler wants to resume a thread of `sp` on this core: takes the mark if no other core
/// has it. `false`: a thread of this address space is in the kernel elsewhere – try another thread.
pub fn try_take(sp: &Arc<AddrSpace>) -> bool {
    if sp.smp.busy.swap(true, Ordering::Acquire) {
        return false;
    }
    sp.smp.has(crate::percpu::id());
    // (it is the turn of those who waited; who still does is noted at the next look)
    sp.smp.since.store(0, Ordering::Relaxed);
    sp.smp.until.store(0, Ordering::Relaxed);
    put(sp, true);
    true
}

/// The scheduler resumes a thread of `sp` that goes on in user code and needs nothing of its address space: without the
/// mark, which another core may have.
pub fn join(sp: &Arc<AddrSpace>) {
    put(sp, false);
}

fn put(sp: &Arc<AddrSpace>, held: bool) {
    let s = slot();
    // SAFETY: this core's own slot (see `Slot`); the scheduler put nothing there since `clear`.
    unsafe { *s.space.get() = Some(sp.clone()) };
    s.first.store(false, Ordering::Relaxed);
    s.last.store(0, Ordering::Relaxed);
    s.held.store(held, Ordering::Relaxed);
}

/// The thread that gets this core now makes a call it waited to make: the mark stays free for it on its way there.
pub fn first() {
    slot().first.store(true, Ordering::Relaxed);
}

/// Whether this core has the mark of the address space of its thread.
pub fn held() -> bool {
    slot().held.load(Ordering::Relaxed)
}

/// Entry into the kernel from user code: waits until no other thread of the address space is in
/// the kernel, for `ns` at most (with [`SPIN_NS`] also for what the thread leaves to the others, [`SHARE`]).
/// `Some(true)`: threads of this address space were told to end (`proc::quit_if_asked`); `None`: another core still
/// has the mark.
pub fn enter(ns: u64) -> Option<bool> {
    let (s, me) = (slot(), crate::percpu::id());
    // SAFETY: this core's own slot (see `Slot`).
    let Some(sp) = (unsafe { (*s.space.get()).as_ref() }) else { return Some(false) };
    // (only a call or a missing page, which can step aside, goes last)
    let last = if ns == SPIN_NS { s.last.swap(0, Ordering::Relaxed) } else { 0 };
    let (mut start, mut waited) = (0, 0);
    loop {
        if sp.smp.take(me, waited < last) {
            s.held.store(true, Ordering::Relaxed);
            return Some(sp.smp.gone.load(Ordering::Relaxed));
        }
        let now = crate::arch::uptime_ns();
        if start == 0 {
            start = now;
        }
        waited = now - start;
        // (if nobody came for the mark, this core may be the one that has to run who waits for it)
        if waited >= ns && (waited >= last || sp.smp.taken.load(Ordering::Relaxed) < start) {
            return None;
        }
        if sp.mark_taken() {
            sp.smp.come();
        }
        crate::wachhund::waits(sp.smp.core.load(Ordering::Relaxed));
        crate::arch::pause();
    }
}

/// A ready thread of `sp` waits for the mark: the core that gives it back wakes a sleeping core.
pub fn want(sp: &Arc<AddrSpace>) {
    if !sp.smp.wanted.load(Ordering::Relaxed) {
        sp.smp.wanted.swap(true, Ordering::SeqCst);
    }
}

/// The scheduler looks at a ready thread of `sp`: whether another core holds the mark. If so the
/// address space remembers that it is wanted – noted before the second look at the mark, so the
/// holder either sees the note when it gives the mark back or this core sees the mark free.
pub fn wait_for(sp: &Arc<AddrSpace>) -> bool {
    if !sp.smp.busy.load(Ordering::SeqCst) {
        return false;
    }
    want(sp);
    sp.smp.come();
    if sp.smp.since.load(Ordering::Relaxed) == 0 {
        sp.smp.since.store(crate::arch::uptime_ns(), Ordering::Relaxed);
    }
    sp.smp.busy.load(Ordering::SeqCst)
}

/// Gives the mark back if this core holds it. `user`: the thread goes on in user code – a core
/// that wanted the address space is woken now; else this core is back in the scheduler and
/// settles that with its next pick (`proc::nap`).
fn release(user: bool) {
    let s = slot();
    if !s.held.swap(false, Ordering::Relaxed) {
        return;
    }
    // SAFETY: this core's own slot (see `Slot`).
    let Some(sp) = (unsafe { (*s.space.get()).as_ref() }) else { return };
    sp.settle();
    let first = s.first.swap(false, Ordering::Relaxed);
    if sp.is_multi() {
        sp.smp.next_goes(s, user, first);
    }
    // (an exchange, not a plain store: a full barrier before the look at `wanted`, see `wait_for`)
    sp.smp.busy.swap(false, Ordering::SeqCst);
    if !sp.smp.wanted.load(Ordering::SeqCst) {
        return;
    }
    if !user {
        crate::proc::nap::owe(Arc::as_ptr(sp) as usize);
    } else if sp.smp.wanted.swap(false, Ordering::SeqCst) {
        crate::proc::nap::released();
    }
}

/// Right before user code runs again (interrupts are off): the other cores flush if they must,
/// the pages that waited are freed, the mark is free again.
pub fn leave() {
    release(true);
}

/// The thread is off this core: the mark is given back and the address space is no longer kept
/// (it is freed here if its group ended meanwhile – call with the kernel's own tables loaded).
pub fn clear() {
    release(false);
    // SAFETY: this core's own slot (see `Slot`).
    let old = unsafe { (*slot().space.get()).take() };
    drop(old);
}

/// What a core held before it lent itself to another thread (`proc/lend.rs`).
pub struct Parked(Option<Arc<AddrSpace>>, bool);

impl Parked {
    /// The thread on this core does not have its address space, a sibling has it: it waits for nothing that a loan could
    /// bring, an interrupt took it out of its code ([`enter`]).
    pub fn waits(&self) -> bool {
        self.0.is_some() && !self.1
    }
}

/// Puts this core's entry aside without giving the mark back: the thread it belongs to waits in
/// the kernel and goes on after [`unpark`].
pub fn park() -> Parked {
    let s = slot();
    // SAFETY: this core's own slot (see `Slot`); interrupts are off (`proc::lend::until`).
    Parked(unsafe { (*s.space.get()).take() }, s.held.swap(false, Ordering::Relaxed))
}

/// Puts back what [`park`] took (the slot is empty: the lent thread's entry was cleared).
pub fn unpark(p: Parked) {
    let s = slot();
    // SAFETY: this core's own slot (see `Slot`); interrupts are off.
    unsafe { *s.space.get() = p.0 };
    s.held.store(p.1, Ordering::Relaxed);
}

/// `execve`: the running thread moves from its old address space to `new` (which nobody else
/// knows yet) and keeps working in the kernel there.
pub fn exec(new: Arc<AddrSpace>) {
    clear();
    let taken = try_take(&new);
    debug_assert!(taken);
}
