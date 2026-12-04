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
use core::sync::atomic::{AtomicBool, Ordering};

/// Pages waiting for the other cores' flush at most; beyond it the flush is done on the spot.
const LATE_MAX: usize = 4096;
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
    /// more than one task runs in this address space (set once, at the first thread or `vfork`)
    multi: AtomicBool,
    /// another core may hold a translation that the page table no longer grants
    stale: AtomicBool,
    /// a thread of this address space was told to end (`execve` of a sibling): asked at each entry
    gone: AtomicBool,
    /// pages that left the page table and wait for the other cores' flush
    late: spin::Mutex<Vec<u64>>,
}

impl AddrSpace {
    /// From now on several tasks run in this address space.
    pub fn set_multi(&self) {
        self.smp.multi.store(true, Ordering::Relaxed);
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

    /// Frees the own page `pa` that just left the page table – at once when only one task runs
    /// here, else after the other cores flushed.
    pub(super) fn retire(&self, pa: u64) {
        if !self.smp.multi.load(Ordering::Relaxed) {
            crate::mem::free_page(pa);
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
            crate::mem::free_page(pa);
        } else {
            LOST.fetch_add(1, Ordering::Relaxed);
        }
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
            crate::mem::free_page(*pa);
        }
        crate::heap::kernel(|| drop(pages));
    }

    /// The address space ends: nobody runs in it any more, the waiting pages go.
    pub(super) fn free_late(&mut self) {
        for pa in core::mem::take(self.smp.late.get_mut()) {
            crate::mem::free_page(pa);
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
    // SAFETY: this core's own slot (see `Slot`); the scheduler put nothing there since `clear`.
    unsafe { *s.space.get() = Some(sp.clone()) };
    s.held.store(true, Ordering::Relaxed);
    true
}

/// Entry into the kernel from user code: waits until no other thread of the address space is in
/// the kernel. `true`: threads of this address space were told to end (`proc::quit_if_asked`).
pub fn enter() -> bool {
    let s = slot();
    // SAFETY: this core's own slot (see `Slot`).
    let Some(sp) = (unsafe { (*s.space.get()).as_ref() }) else { return false };
    while sp.smp.busy.swap(true, Ordering::Acquire) {
        crate::arch::pause();
    }
    s.held.store(true, Ordering::Relaxed);
    sp.smp.gone.load(Ordering::Relaxed)
}

/// Right before user code runs again, or when the thread left the processor inside the kernel:
/// the other cores flush if they must, the pages that waited are freed, the mark is free again.
pub fn leave() {
    let s = slot();
    if !s.held.swap(false, Ordering::Relaxed) {
        return;
    }
    // SAFETY: this core's own slot (see `Slot`).
    if let Some(sp) = unsafe { (*s.space.get()).as_ref() } {
        sp.settle();
        sp.smp.busy.store(false, Ordering::Release);
    }
}

/// The thread is off this core: the mark is given back and the address space is no longer kept
/// (it is freed here if its group ended meanwhile – call with the kernel's own tables loaded).
pub fn clear() {
    leave();
    // SAFETY: this core's own slot (see `Slot`).
    let old = unsafe { (*slot().space.get()).take() };
    drop(old);
}

/// `execve`: the running thread moves from its old address space to `new` (which nobody else
/// knows yet) and keeps working in the kernel there.
pub fn exec(new: Arc<AddrSpace>) {
    clear();
    let taken = try_take(&new);
    debug_assert!(taken);
}
