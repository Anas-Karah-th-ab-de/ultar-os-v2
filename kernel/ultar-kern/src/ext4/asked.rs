//! Counts how often a thread asks for memory. Only for the host tests of `tools/fuzz/kern`, which build ext4.rs
//! unchanged (`find_tests.rs` there holds a lookup to a few requests); it stands here because `unsafe` does.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

std::thread_local! {
    static ASKED: Cell<u64> = const { Cell::new(0) };
}

/// How often this thread has asked for memory so far.
pub fn asked() -> u64 {
    ASKED.with(Cell::get)
}

fn count() {
    // (a thread that ends has no counter any more)
    let _ = ASKED.try_with(|n| n.set(n.get() + 1));
}

struct Counting;

// SAFETY: every request goes to `System` as it came, and counting asks for no memory itself.
unsafe impl GlobalAlloc for Counting {
    // SAFETY: what the trait demands of the caller holds for `System` too.
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        // SAFETY: the caller's layout, unchanged.
        unsafe { System.alloc(l) }
    }

    // SAFETY: as for `alloc`.
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: `p` came from `System` with this layout.
        unsafe { System.dealloc(p, l) }
    }

    // SAFETY: as for `alloc`.
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count();
        // SAFETY: `p` came from `System` with this layout.
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;
