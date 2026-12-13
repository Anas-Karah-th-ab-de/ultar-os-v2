//! Guard pages below the kernel stacks in the identity map (see `kstack.rs`).

use super::{kernel_pml4, tab, ADDR, HUGE, NX, P, PCD, PWT, W};

/// Bit 11 (free for software) of a kernel 4-KiB entry: the page is the guard page below a kernel stack.
const GUARD_PAGE: u64 = 0x800;
/// Bit 11 of a kernel page-directory entry (ignored by the processor in an entry that points to a
/// table): this table of 4-KiB pages was made here for a guard page, so it may be given back here.
/// Tables split elsewhere (`wx.rs`: the kernel image, `set_page`) come partly from the start-up pool
/// and are not this module's: merging and freeing one of them freed a page twice or one the page
/// allocator never handed out (HW-9 D2: `fehlfreigaben-orte seiten:src/paging/guard.rs`).
const GUARD_TABLE: u64 = 0x800;
/// Tables of 4-KiB pages made for guard pages and not freed yet (`/proc/ultar/gruppen`).
pub static SPLIT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Accessed and dirty bits: the processor sets them, they say nothing about the mapping.
const AD: u64 = 0x60;
/// Tables of 4-KiB pages given back to a 2-MiB page: (table, TLB generation). A table is freed once
/// every core dropped its cached translations after that (it may still walk it until then).
static GUARDS: spin::Mutex<alloc::vec::Vec<(u64, u64)>> = spin::Mutex::new(alloc::vec::Vec::new());
/// Merges left out because every slot above was taken (the 2-MiB page stays split).
pub static SKIPPED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Make the identity-mapped kernel page at `va` (4 KiB aligned) a guard page without access (`guard`)
/// or reachable again. The 2-MiB page around it becomes a table of 4-KiB pages with the same rights
/// first (it stays split). The tables below the top level are shared by every address space, so the
/// change holds everywhere. `false`: the page lies outside the identity map or no table page was left.
pub fn set_guard(va: u64, guard: bool) -> bool {
    let mut retired = GUARDS.lock();
    free_flushed(&mut retired);
    let l4 = tab(kernel_pml4())[((va >> 39) & 511) as usize];
    if l4 & P == 0 {
        return false;
    }
    let l3 = tab(l4)[((va >> 30) & 511) as usize];
    if l3 & P == 0 || l3 & HUGE != 0 {
        return false;
    }
    let l2 = &mut tab(l3)[((va >> 21) & 511) as usize];
    if *l2 & P == 0 {
        return false;
    }
    if *l2 & HUGE != 0 {
        if !guard {
            return true;
        }
        let Some(pt) = crate::mem::alloc_page_kernel() else {
            return false;
        };
        let base = *l2 & ADDR & !0x1f_ffff;
        // the PAT bit sits at bit 12 in a 2-MiB entry and at bit 7 in a 4-KiB entry
        let flags = (*l2 & (P | W | PWT | PCD | NX)) | if *l2 & (1 << 12) != 0 { HUGE } else { 0 };
        for (i, e) in tab(pt).iter_mut().enumerate() {
            *e = (base + i as u64 * 4096) | flags;
        }
        *l2 = pt | P | W | GUARD_TABLE;
        SPLIT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    let pt = *l2 & ADDR;
    let e = &mut tab(pt)[((va >> 12) & 511) as usize];
    *e = if guard {
        (*e & !P) | GUARD_PAGE
    } else {
        (*e | P) & !GUARD_PAGE
    };
    // SAFETY: invalidates the translation of one address (and the 2-MiB one it came from) on this core;
    // the others drop theirs at their next change of address space at the latest.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) va) };
    // the last guard of this 2-MiB page went: one 2-MiB page again, the table goes once no core can
    // walk it any more (else every stack ever made would leave a table behind)
    if !guard && *l2 & GUARD_TABLE != 0 {
        let t = tab(pt);
        let first = t[0] & !AD;
        let same = t
            .iter()
            .enumerate()
            .all(|(i, &x)| x & !AD == first + i as u64 * 4096)
            && first & P != 0
            && first & 0x1f_ffff & ADDR == 0;
        // a burst of ending processes can retire many tables before the other cores flushed: the
        // list grows (a fixed list left the 2-MiB pages split for good once it was full)
        let room = same && crate::heap::kernel(|| retired.try_reserve(1)).is_ok();
        if same && !room {
            SKIPPED.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        }
        if room {
            let pat = if first & HUGE != 0 { 1 << 12 } else { 0 };
            *l2 = (first & (ADDR | P | W | PWT | PCD | NX)) | HUGE | pat;
            retired.push((pt, crate::apic::ask_tlb_flush()));
        }
    }
    true
}

/// Frees the retired tables every core has stopped walking.
fn free_flushed(retired: &mut alloc::vec::Vec<(u64, u64)>) {
    retired.retain(|&(pt, gen)| {
        if !crate::apic::tlb_flushed_since(gen) {
            return true;
        }
        crate::mem::free_page(pt);
        SPLIT.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
        false
    });
    // a burst of ending processes grew the list to thousands of entries; it gives the room back once
    // they are freed (HW-9 E3: after the flood of 8191 processes the kernel kept 128 KiB = 8192 entries)
    if retired.capacity() > 64 && retired.len() * 4 < retired.capacity() {
        let keep = (retired.len() * 2).max(16);
        crate::heap::kernel(|| retired.shrink_to(keep));
    }
}

/// Frees retired tables when nobody else is at the list (the scheduler calls this now and then,
/// so that the tables of the last stacks that ended do not wait for the next stack).
pub fn reclaim() {
    if let Some(mut r) = GUARDS.try_lock() {
        if !r.is_empty() {
            free_flushed(&mut r);
        }
    }
}

/// Copies a kernel page directory for a process: every entry that points to a kernel table of 4-KiB
/// pages becomes the 2-MiB page it stands for (the process' tables never point to such a table, so
/// it can be freed). Under the lock of the guard pages: no table goes away meanwhile.
pub fn copy_pd(pd: &mut [u64; 512], from: &[u64; 512]) {
    let _g = GUARDS.lock();
    pd.copy_from_slice(from);
    for e in pd
        .iter_mut()
        .filter(|e| **e & P != 0 && **e & HUGE == 0 && **e & super::OWN == 0)
    {
        let t = tab(*e & ADDR);
        let first = t[0] & !AD;
        // a table with pages of different rights (the kernel image, `wx.rs`) is never freed: shared
        if t.iter().any(|&x| x & (W | NX) != first & (W | NX)) {
            continue;
        }
        let pat = if first & HUGE != 0 { 1 << 12 } else { 0 };
        *e = ((first & ADDR) & !0x1f_ffff) | (first & (W | PWT | PCD | NX)) | P | HUGE | pat;
    }
}

/// Whether `va` lies in the guard page below a kernel stack (a fault there is a stack overrun).
pub fn is_guard(va: u64) -> bool {
    let mut t = kernel_pml4();
    if t == 0 {
        return false;
    }
    for sh in [39u64, 30, 21] {
        let e = tab(t)[((va >> sh) & 511) as usize];
        if e & P == 0 || e & HUGE != 0 {
            return false;
        }
        t = e & ADDR;
    }
    tab(t)[((va >> 12) & 511) as usize] & GUARD_PAGE != 0
}

/// Runs `f` while no table of 4-KiB pages is freed (a walk of the kernel's tables, `wx::count`).
pub fn locked<R>(f: impl FnOnce() -> R) -> R {
    let _g = GUARDS.lock();
    f()
}
