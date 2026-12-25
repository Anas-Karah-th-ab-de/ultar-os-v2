//! Threads of one address space on several cores at once.
//!
//! In user code they run side by side. In the kernel only one of them is at work at a time: a core
//! takes the address space's *mark* when it enters the kernel from user code (or picks a thread to
//! resume) and gives it back right before user code runs again, or when the thread leaves the
//! processor. Everything the kernel does to one address space – page tables, reserved ranges, the
//! group's state – stays the work of one core at a time, as it was while a group ran on one core only.
//!
//! What the mark does not cover is the other cores' cached translations. A page that leaves an
//! address space shared by threads is therefore not freed at once: it waits until every core in user
//! code dropped its translations ([`leave`]), so no thread can reach memory that already belongs
//! to somebody else.

use super::AddrSpace;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Pages waiting for the other cores' flush at most; beyond it the flush is done on the spot.
const LATE_MAX: usize = 4096;
/// Rounds [`AddrSpace::rights_gone`] asks the other cores (each waits some milliseconds at most).
const ASKED: usize = 100;
/// Pages given up because no core could be asked and nothing could remember them (`lost`).
static LOST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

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
}

// SAFETY: a slot is only touched by its own core, with interrupts off or from the scheduler loop,
// whose interrupts never reach it (they do not come from user code).
unsafe impl Sync for Slot {}

static SLOTS: [Slot; crate::arch::MAXCPU] = [const { Slot { space: UnsafeCell::new(None), held: AtomicBool::new(false) } }; crate::arch::MAXCPU];

fn slot() -> &'static Slot {
    &SLOTS[crate::percpu::id() % SLOTS.len()]
}

/// The scheduler wants to resume a thread of `sp` on this core: takes the mark if no other core
/// has it. `false`: a thread of this address space is in the kernel elsewhere – try another thread.
pub fn try_take(sp: &Arc<AddrSpace>) -> bool {
    if sp.smp.busy.swap(true, Ordering::Acquire) {
        return false;
    }
    let s = slot();
    sp.smp.core.store(crate::percpu::id(), Ordering::Relaxed);
    // SAFETY: this core's own slot (see `Slot`); the scheduler put nothing there since `clear`.
    unsafe { *s.space.get() = Some(sp.clone()) };
    s.held.store(true, Ordering::Relaxed);
    true
}

/// Entry into the kernel from user code: waits until no other thread of the address space is in
/// the kernel. `true`: threads of this address space were told to end (`proc::quit_if_asked`).
pub fn enter() -> bool {
    let (s, mut next) = (slot(), 0);
    loop {
        // SAFETY: this core's own slot (see `Slot`); looked up anew each time, `standing` may put it aside for a
        // moment (`park`).
        let Some(sp) = (unsafe { (*s.space.get()).as_ref() }) else { return false };
        if !sp.smp.busy.swap(true, Ordering::Acquire) {
            sp.smp.core.store(crate::percpu::id(), Ordering::Relaxed);
            s.held.store(true, Ordering::Relaxed);
            return sp.smp.gone.load(Ordering::Relaxed);
        }
        crate::wachhund::waits(sp.smp.core.load(Ordering::Relaxed));
        crate::proc::between::standing(&mut next);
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
    /// The thread on this core still waits for its turn in its address space ([`enter`]): another core changes the
    /// tables there, and coming back to them from a loan changes them, too (`guard::show`).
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
