//! The frames of page tables: a fixed pool in the kernel image for the first tables, and the view of
//! any table frame through the identity map.

use super::ADDR;
use core::sync::atomic::{AtomicUsize, Ordering};

#[repr(C, align(4096))]
struct Page([u64; 512]);

const POOL_N: usize = 160;
static mut POOL: [Page; POOL_N] = [const { Page([0; 512]) }; POOL_N];
static POOL_USED: AtomicUsize = AtomicUsize::new(0);

/// A zeroed page from the pool in the kernel image; `None` once all are handed out.
pub(super) fn pool_page() -> Option<u64> {
    let i = POOL_USED
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < POOL_N).then_some(n + 1)
        })
        .ok()?;
    // SAFETY: the counter hands slot `i < POOL_N` out exactly once, so this page belongs to the
    // caller alone; it is 4096-aligned (`Page`) and only ever reached through raw pointers.
    unsafe {
        let p = core::ptr::addr_of_mut!(POOL[i]) as u64;
        core::ptr::write_bytes(p as *mut u8, 0, 4096);
        Some(p)
    }
}

/// A page table by its physical address. Only for frames that are page tables of the kernel or of
/// an address space (from `table_page`, `mem::alloc_page` or an entry of such a table).
#[inline]
pub(super) fn tab(pa: u64) -> &'static mut [u64; 512] {
    // SAFETY: masked to a 4096-aligned table frame, identity-mapped; callers keep the reference for
    // one step of a walk, and tables change under `KMAP`, at start-up or under the space's mark.
    unsafe { &mut *((pa & ADDR) as *mut [u64; 512]) }
}
