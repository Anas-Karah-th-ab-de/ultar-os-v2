//! Zeroed pages for users that do not look into the CPU's caches.

/// Writes the zeroed page `p` out of the CPU's caches: it was zeroed through the kernel's
/// cached view, and a write-combining user or a non-coherent GPU must not miss those zeros nor
/// have a cache line written over its data later.
pub(super) fn flush_page(p: u64) {
    for line in (p..p + 4096).step_by(64) {
        // SAFETY: `line` lies in the page just allocated, identity-mapped in the kernel.
        unsafe { core::arch::x86_64::_mm_clflush(line as *const u8) };
    }
}

/// Zeroes the run at `base` (`bytes`, a multiple of 8) with stores that go around the CPU's caches
/// (`movnti`, a line still in a cache is written back and dropped first): what a write-combining user
/// or a non-coherent GPU reads is the zero, as after zeroing and flushing every line ([`flush_page`]),
/// at a fraction of the cost (a model of 36 GB in GPU buffers is 560 million flushed lines).
pub(super) fn zero_uncached(base: u64, bytes: u64) {
    for at in (base..base + bytes).step_by(8) {
        // SAFETY: `at` lies in the run just taken from the allocator (identity-mapped, 8-aligned).
        unsafe { core::arch::x86_64::_mm_stream_si64(at as *mut i64, 0) };
    }
    // SAFETY: orders the streaming stores before the pages are handed out.
    unsafe { core::arch::x86_64::_mm_sfence() };
}
