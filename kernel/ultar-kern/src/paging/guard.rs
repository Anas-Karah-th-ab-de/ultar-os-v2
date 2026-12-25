//! Guard pages below the kernel stacks in the identity map (see `kstack.rs`).

use super::{kernel_pml4, tab, ADDR, HUGE, NX, OWN, P, PCD, PWT, W, WIN_END};
use core::sync::atomic::{AtomicU64, Ordering};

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
        let Some(pt) = crate::mem::alloc_page_kernel() else { return false };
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
    *e = if guard { (*e & !P) | GUARD_PAGE } else { (*e | P) & !GUARD_PAGE };
    // SAFETY: invalidates the translation of one address (and the 2-MiB one it came from) on this core;
    // the others drop theirs at their next change of address space at the latest.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) va) };
    // the last guard of this 2-MiB page went: one 2-MiB page again, the table goes once no core can
    // walk it any more (else every stack ever made would leave a table behind)
    if !guard && *l2 & GUARD_TABLE != 0 {
        let t = tab(pt);
        let first = t[0] & !AD;
        let same = t.iter().enumerate().all(|(i, &x)| x & !AD == first + i as u64 * 4096) && first & P != 0 && first & 0x1f_ffff & ADDR == 0;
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

/// Copies the kernel page directory for the GiB around `va` for a process: every entry that points to a kernel
/// table of 4-KiB pages becomes the 2-MiB page it stands for, so that table can be freed – [`show_all`] puts those
/// with the guard page of a kernel stack that is in use in this process back. Under the lock of the guard pages: no
/// table goes away meanwhile.
pub(super) fn copy_pd(pd: &mut [u64; 512], from: &[u64; 512]) {
    let _g = GUARDS.lock();
    pd.copy_from_slice(from);
    for e in pd.iter_mut().filter(|e| **e & P != 0 && **e & HUGE == 0 && **e & OWN == 0) {
        let t = tab(*e & ADDR);
        // a table with pages of different rights (the kernel image, `wx.rs`) is never freed: shared
        if t.iter().all(|&x| x & (W | NX) == t[0] & (W | NX)) {
            *e = whole(t);
        }
    }
}

/// The process with the top table `top` has the own page directory `pd` for the GiB around `va` now, a copy of the
/// kernel's `from`: the guard pages of the kernel stacks in use in this process hold in it, too. (After `pd` is in its
/// place: a core that begins to work in the process at this moment finds it there, or is found here.)
pub(super) fn show_all(pd: &mut [u64; 512], from: &[u64; 512], top: u64, va: u64) {
    let _s = SHOWING.lock();
    for s in SHOWN.iter().filter(|s| s.top.load(Ordering::Relaxed) == top) {
        let guard = s.guard.load(Ordering::Relaxed);
        if guard >> 30 == va >> 30 {
            s.put(&mut pd[(guard >> 21) as usize & 511], from[(guard >> 21) as usize & 511]);
        }
    }
}

/// The 2-MiB page that the table of 4-KiB pages `t` stands for.
fn whole(t: &[u64; 512]) -> u64 {
    let first = t[0] & !AD;
    // (the PAT bit sits at bit 7 in a 4-KiB entry and at bit 12 in a 2-MiB entry)
    let pat = if first & HUGE != 0 { 1 << 12 } else { 0 };
    ((first & ADDR) & !0x1f_ffff) | (first & (W | PWT | PCD | NX)) | P | HUGE | pat
}

/// The process a core works in, for the guard page below the kernel stack in use there ([`show`]). Read and
/// written only with [`SHOWING`].
struct Shown {
    /// Its top table; 0: none.
    top: AtomicU64,
    /// The guard page.
    guard: AtomicU64,
    /// The entry of the process' own page directory that points to the table with the guard page now (its
    /// address; 0: none, the process uses the kernel's directory there).
    entry: AtomicU64,
    /// What stood in that entry before: [`hide`] puts it back.
    before: AtomicU64,
}

static SHOWN: [Shown; crate::arch::MAXCPU] = [const { Shown::none() }; crate::arch::MAXCPU];
/// One core at a time shows or hides a guard page. (The mark of the address space does not do for it: a thread that did
/// not get the mark leaves its core, too, and one in user code comes to a core without it, `mark.rs`.)
static SHOWING: spin::Mutex<()> = spin::Mutex::new(());

impl Shown {
    const fn none() -> Shown {
        Shown { top: AtomicU64::new(0), guard: AtomicU64::new(0), entry: AtomicU64::new(0), before: AtomicU64::new(0) }
    }

    /// `e` (of the process' own page directory) becomes the kernel's entry `k` for the same 2 MiB if the
    /// table there holds the guard page; what stood there is kept for [`hide`].
    fn put(&self, e: &mut u64, k: u64) {
        let page = (self.guard.load(Ordering::Relaxed) >> 12) as usize & 511;
        if k & P == 0 || k & HUGE != 0 || tab(k)[page] & GUARD_PAGE == 0 {
            return;
        }
        let at = e as *mut u64 as u64;
        // (another thread of the process, on a stack beside this one, shows the table already)
        let other = SHOWN.iter().find(|o| o.entry.load(Ordering::Relaxed) == at).map(|o| o.before.load(Ordering::Relaxed));
        if let Some(before) = exchange(at, k) {
            self.before.store(other.unwrap_or(before), Ordering::Relaxed);
            self.entry.store(at, Ordering::Relaxed);
        }
    }
}

/// Puts `new` into the page-directory entry at `at`, unless a table of the process stands there: whoever has the mark
/// of the address space may put one there at any moment. What stood there before; `None`: a table of the process.
fn exchange(at: u64, new: u64) -> Option<u64> {
    // SAFETY: an entry of a page directory of the address space this core works in: the core keeps that alive until
    // `mark::clear`, and its directories stay as long as it lives. The processor and other cores change the entry only
    // as a whole.
    let e = unsafe { AtomicU64::from_ptr(at as *mut u64) };
    let free = |now: u64| (now & OWN == 0).then_some(new);
    e.fetch_update(Ordering::AcqRel, Ordering::Acquire, free).ok()
}

/// The entry for the 2 MiB around `va` in the page directory below the top table `top`; `None` if there is
/// none, or with `own` if it is not the address space's own.
fn directory_entry(top: u64, va: u64, own: bool) -> Option<&'static mut u64> {
    let mut t = top;
    for sh in [39u64, 30] {
        let e = tab(t)[((va >> sh) & 511) as usize];
        if e & P == 0 || e & HUGE != 0 || own && e & OWN == 0 {
            return None;
        }
        t = e & ADDR;
    }
    Some(&mut tab(t)[((va >> 21) & 511) as usize])
}

/// The guard page below the kernel stack of the thread on this core; `None`: no thread.
fn own_guard() -> Option<u64> {
    let below = (crate::proc::KSTACK + crate::kstack::GUARD) as u64;
    crate::percpu::me().kstack_top.checked_sub(below)
}

/// This core works from now on with the tables below `top` and the kernel stack of its thread: the guard
/// page below that stack holds in this address space too.
///
/// A process with pages below 2 GiB has own copies of the kernel's page directories, and those show the
/// memory around the kernel stacks as 2-MiB pages ([`copy_pd`]). Until 25.12.2026 a stack that ran over its
/// end in a system call therefore wrote into whatever lay below it; that was found at the end of the call,
/// if the call came to an end. The table with the guard page is shown only while its stack is in use
/// ([`hide`]): the guard page keeps it from being freed meanwhile.
pub(super) fn show(top: u64) {
    let _s = SHOWING.lock();
    hide_here();
    // (above, no process has an own copy)
    let Some(guard) = own_guard().filter(|g| *g < WIN_END) else { return };
    let s = &SHOWN[crate::percpu::id() % SHOWN.len()];
    s.guard.store(guard, Ordering::Relaxed);
    s.top.store(top, Ordering::Relaxed);
    if let (Some(e), Some(k)) = (directory_entry(top, guard, true), directory_entry(kernel_pml4(), guard, false)) {
        s.put(e, *k);
    }
}

/// The thread is off this core, whose tables are the kernel's own again; before the address space is let go
/// (`mark::clear`).
///
/// The entry gets back what stood in it, never a 2-MiB page worked out from the table: at the edges of the
/// kernel image, whose first and last 2 MiB hold free memory, too, and so kernel stacks, a process uses the
/// kernel's own table ([`copy_pd`]), because its pages have different rights. Made one page with the rights of
/// its first, the kernel's code in it could not run any more, and the next change into this process stopped the
/// machine (25.12.2026, `weckziel` with 48 threads and 2 processors, 8 of 10 starts).
pub fn hide() {
    let _s = SHOWING.lock();
    hide_here();
}

fn hide_here() {
    let s = &SHOWN[crate::percpu::id() % SHOWN.len()];
    if s.top.load(Ordering::Relaxed) == 0 {
        return;
    }
    let entry = s.entry.load(Ordering::Relaxed);
    s.top.store(0, Ordering::Relaxed);
    s.entry.store(0, Ordering::Relaxed);
    // (another thread of the process can run on a stack beside this one)
    if entry != 0 && !SHOWN.iter().any(|o| o.entry.load(Ordering::Relaxed) == entry) {
        exchange(entry, s.before.load(Ordering::Relaxed));
    }
}

/// Whether the guard page below the kernel stack in use has no access in the tables this core walks right
/// now (`/proc/ultar/sicherheit`); `None`: no thread.
pub fn holds() -> Option<bool> {
    let guard = own_guard().filter(|_| crate::percpu::me().current != 0)?;
    let mut t: u64;
    // SAFETY: reading CR3 has no effect; the tables below it are the ones in use.
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) t, options(nomem, nostack, preserves_flags)) };
    for sh in [39u64, 30, 21, 12] {
        let e = tab(t)[((guard >> sh) & 511) as usize];
        if e & P == 0 {
            return Some(true);
        }
        if e & HUGE != 0 {
            break;
        }
        t = e & ADDR;
    }
    Some(false)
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
