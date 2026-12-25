//! Kernel stacks with a guard page below them. A stack that runs over its size meets a page without
//! access: the fault cannot be pushed on the stack any more and becomes a double fault on the own
//! IST stack of the core (`arch.rs`), which reports it – instead of silently overwriting the memory
//! that lies below the stack (another process' stack, page tables, heap objects). The guard page holds in
//! the kernel's own tables and in those of the process whose thread runs on the stack (`paging/guard.rs`).

use alloc::alloc::{alloc_zeroed, dealloc, Layout};

/// Size of the guard page.
pub const GUARD: usize = 4096;

/// A zeroed kernel stack of `len` bytes; the page below it has no access while it lives.
pub struct KStack {
    base: *mut u8,
    len: usize,
    guarded: bool,
}

// SAFETY: the block belongs to this value alone; it is plain memory.
unsafe impl Send for KStack {}
// SAFETY: shared access hands out only `&[u8]`.
unsafe impl Sync for KStack {}

impl KStack {
    /// A new stack, `None` if memory is refused (the limits of the current group apply).
    pub fn new(len: usize) -> Option<KStack> {
        let layout = Layout::from_size_align(len + GUARD, GUARD).ok()?;
        let base = crate::heap::fallible(|| {
            // SAFETY: the layout has a non-zero size.
            let p = unsafe { alloc_zeroed(layout) };
            if p.is_null() {
                Err(())
            } else {
                Ok(p)
            }
        })
        .ok()?;
        let guarded = crate::paging::set_guard(base as u64, true);
        Some(KStack { base, len, guarded })
    }

    /// Whether the page below the stack really has no access (the tables allowed the split).
    pub fn guarded(&self) -> bool {
        self.guarded
    }

    /// A stack that lives for ever (the scheduler stack of a core).
    pub fn leak(self) -> &'static mut [u8] {
        let s = core::mem::ManuallyDrop::new(self);
        // SAFETY: the block is never freed; the usable part lies above the guard page.
        unsafe { core::slice::from_raw_parts_mut(s.base.add(GUARD), s.len) }
    }
}

impl core::ops::Deref for KStack {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        // SAFETY: `len` bytes above the guard page belong to this block.
        unsafe { core::slice::from_raw_parts(self.base.add(GUARD), self.len) }
    }
}

impl core::ops::DerefMut for KStack {
    fn deref_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `deref`, and `&mut self` makes the access exclusive.
        unsafe { core::slice::from_raw_parts_mut(self.base.add(GUARD), self.len) }
    }
}

impl Drop for KStack {
    fn drop(&mut self) {
        // the guard page goes back to the allocator: it must be reachable again first
        if self.guarded {
            crate::paging::set_guard(self.base as u64, false);
        }
        // SAFETY: `base` came from `alloc_zeroed` with this layout and is freed once.
        unsafe { dealloc(self.base, Layout::from_size_align_unchecked(self.len + GUARD, GUARD)) };
    }
}
