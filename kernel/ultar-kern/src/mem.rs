//! Physical memory of the Ultar kernel: page frames from the UEFI memory map, handed out by a buddy
//! allocator. Everything else builds on it: user pages and page tables (`paging.rs`), DMA buffers of
//! the drivers, and the kernel heap (`heap.rs`).
//!
//! The firmware mapped all memory 1:1 (virtual = physical) and the kernel keeps that, so a page
//! address is also the pointer to it.
//!
//! Every page that is handed out is charged to a resource group (`groups.rs`, plan §3.7): the page
//! header remembers the owner, freeing un-charges it. Requests come in two kinds:
//!
//! * **with policy** ([`alloc_page`], fallible heap requests): limits of the group, the protected
//!   minimum of `system`/`session`, the fair-share rule and the kernel reserve apply; a refusal is
//!   reported to the caller (`ENOMEM`, or the end of the faulting process) – never a panic;
//! * **forced** (small kernel objects, DMA): only physical exhaustion can refuse them, and the
//!   reserve below [`reserve_bytes`] exists so that this does not happen while the kernel handles
//!   a shortage.

use crate::buddy::{Buddy, Meta, CACHE, FREE_PAGES, MAX_ORDER, ST_FREE, ST_HEAP, ST_SLAB, ST_USED};
use crate::efi::Boot;
use crate::groups::{self, Denied};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

/// Size of a page frame.
pub const PAGE: u64 = 4096;
static BUDDY: spin::Mutex<Buddy> = spin::Mutex::new(Buddy { head: [[0; MAX_ORDER + 1]; 2], meta: core::ptr::null_mut(), base: 0, pages: 0, free: 0, cache: [0; CACHE], cached: 0 });
static TOTAL: AtomicU64 = AtomicU64::new(0);
static REGIONS: AtomicU64 = AtomicU64::new(0);
static RESERVE: AtomicU64 = AtomicU64::new(0);
static BAD_FREE: AtomicU64 = AtomicU64::new(0);
/// A refused free: address, pages, kind, the caller's line, the caller's file.
type Refused = (u64, u64, &'static str, u32, &'static str);
/// The first refused frees. No heap: a refused free may come from the heap itself. A bad free stays
/// rare and must be found from one device run (HW-7 D1: one under KVM with 16 cores, no
/// reproduction): `/proc/ultar/gruppen` names the caller.
static BAD_FREE_AT: spin::Mutex<[Refused; 4]> = spin::Mutex::new([(0, 0, "", 0, ""); 4]);

/// Counts a free the page allocator refused and remembers where it came from (first four).
#[track_caller]
fn bad_free(addr: u64, pages: u64, kind: &'static str) {
    let n = BAD_FREE.fetch_add(1, Ordering::Relaxed) as usize;
    let at = core::panic::Location::caller();
    if n < 4 {
        if let Some(mut l) = BAD_FREE_AT.try_lock() {
            l[n] = (addr, pages, kind, at.line(), at.file());
        }
    }
}

/// Where the first refused frees came from (`/proc/ultar/gruppen`, line `fehlfreigaben-orte`).
pub fn bad_free_text() -> alloc::string::String {
    let mut s = alloc::string::String::new();
    for &(addr, pages, kind, line, file) in BAD_FREE_AT.lock().iter().filter(|e| e.3 != 0) {
        s.push_str(&alloc::format!(" {kind}:{file}:{line}:{addr:#x}+{pages}"));
    }
    s
}

/// Refused requests per size (power of two pages, the last entry takes all larger ones), and for the
/// last one: pages asked for, free pages at that moment. A refusal with plenty of free memory means
/// that the memory is in pieces, not that it is used up (OFFEN-PLAN K-5).
static REFUSED: [AtomicU64; MAX_ORDER + 1] = [const { AtomicU64::new(0) }; MAX_ORDER + 1];
static REFUSED_LAST: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

/// Counts a refused request of `pages` pages (policy or no run of that length).
pub(crate) fn note_refused(pages: u64) {
    let order = pages.max(1).next_power_of_two().trailing_zeros() as usize;
    REFUSED[order.min(MAX_ORDER)].fetch_add(1, Ordering::Relaxed);
    REFUSED_LAST[0].store(pages, Ordering::Relaxed);
    REFUSED_LAST[1].store(FREE_PAGES.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Lines `freie-bloecke` (free blocks per size 1, 2, 4 ... pages) and
/// `abgelehnt` (refused requests per size; the last one) of `/proc/ultar/gruppen`.
pub fn pieces_text() -> alloc::string::String {
    // read without the allocator's lock (like `each_slab_page`): a report may be a little stale, and
    // whoever reads it again and again must not hold up every allocation of the machine
    let (meta, pages) = (META[0].load(Ordering::Relaxed) as *const Meta, META[2].load(Ordering::Relaxed));
    let mut blocks = [0u64; MAX_ORDER + 1];
    for i in 0..if meta.is_null() { 0 } else { pages } {
        // SAFETY: `i` is below the array's size; a racing change only makes the report stale.
        let m = unsafe { meta.add(i as usize).read() };
        if m.state == ST_FREE {
            blocks[(m.order as usize).min(MAX_ORDER)] += 1;
        }
    }
    let mut s = alloc::string::String::from("freie-bloecke");
    for n in blocks {
        s.push_str(&alloc::format!(" {n}"));
    }
    s.push_str("\nabgelehnt");
    for n in &REFUSED {
        s.push_str(&alloc::format!(" {}", n.load(Ordering::Relaxed)));
    }
    s.push_str(&alloc::format!(" zuletzt {} seiten bei {} frei\n", REFUSED_LAST[0].load(Ordering::Relaxed), REFUSED_LAST[1].load(Ordering::Relaxed)));
    s
}
/// Page records for readers without the lock: (address of the array, first address covered, pages).
static META: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// Highest address of the working memory according to the firmware map.
pub fn top(boot: &Boot) -> u64 {
    boot.regions().filter(|d| matches!(d.typ, 1..=7 | 9 | 10)).map(|d| d.phys + d.pages * PAGE).max().unwrap_or(1 << 32)
}

const MAXR: usize = 256;

/// Whether the firmware map holds only free memory (or nothing) in the second low window: then no
/// firmware data, no table the kernel reads later and not the kernel itself lie there.
fn window_free(boot: &Boot) -> bool {
    let (w0, w1) = (crate::paging::WIN_LOW, crate::paging::WIN_END);
    let fb_in = crate::paging::fb_in_win_window();
    !fb_in && boot.regions().all(|d| d.phys + d.pages * PAGE <= w0 || d.phys >= w1 || crate::efi::usable(d.typ))
}

/// The machine has 4 GiB of usable memory or more (decided once from the firmware map).
static LARGE: AtomicBool = AtomicBool::new(false);

/// Whether the machine has 4 GiB of usable memory or more.
pub fn large() -> bool {
    LARGE.load(Ordering::Relaxed)
}

/// Whether the third low window (paging.rs `BIG_LOW`) can open: 4 GiB of memory or more, nothing
/// but free memory there in the firmware map, and neither the framebuffer nor the kernel's code.
fn big_window_free(boot: &Boot) -> bool {
    let (b0, b1) = (crate::paging::BIG_LOW, crate::paging::BIG_END);
    let code = big_window_free as *const () as usize as u64;
    large()
        && !crate::paging::fb_in_big_window()
        && !(b0..b1).contains(&code)
        && boot.regions().all(|d| d.phys + d.pages * PAGE <= b0 || d.phys >= b1 || crate::efi::usable(d.typ))
}

/// Usable regions of the firmware map as `(start, end)`, without the firmware stack we still run on
/// and without the windows for user programs below 2 GiB (see paging.rs); nothing below 1 MiB.
// SAFETY: (contract) only reads the stack pointer and the firmware map; called once from `init`.
unsafe fn usable_regions(boot: &Boot, out: &mut [(u64, u64); MAXR]) -> usize {
    let rsp: u64;
    core::arch::asm!("mov {}, rsp", out(reg) rsp);
    let (s0, s1) = ((rsp & !0x1f_ffff).saturating_sub(0x20_0000), (rsp | 0x1f_ffff) + 1);
    let low = crate::paging::USER_LOW_END;
    let bytes: u64 = boot.regions().filter(|d| crate::efi::usable(d.typ)).map(|d| d.pages * PAGE).sum();
    LARGE.store(bytes >= 4 << 30, Ordering::Relaxed);
    let mut n = 0;
    let (w0, w1) = (crate::paging::WIN_LOW, crate::paging::WIN_END);
    let stack_in_window = s0 < w1 && s1 > w0;
    // with KPTI no window costs memory: a program's pages there hang in its own view (paging/sicht.rs); `kpti::init`
    // opens them
    let own = crate::cpuschutz::entscheidung().kpti;
    let open = !own && !stack_in_window && window_free(boot);
    crate::paging::set_win_window(open);
    // a closed window stays the kernel's memory
    let (w0, w1) = if open { (w0, w1) } else { (w1, w1) };
    let (b0, b1) = (crate::paging::BIG_LOW, crate::paging::BIG_END);
    let big = !own && !(s0 < b1 && s1 > b0) && big_window_free(boot);
    crate::paging::set_big_window(big);
    let (b0, b1) = if big { (b0, b1) } else { (b1, b1) };
    let mut add = |start: u64, end: u64| {
        let (start, end) = ((start + PAGE - 1) & !(PAGE - 1), end & !(PAGE - 1));
        // the low windows (paging.rs) hold no kernel memory: the region is split around them
        // (the big window lies below the second one)
        for (a, b) in [(start, end.min(b0)), (start.max(b1), end.min(w0)), (start.max(w1), end)] {
            if b > a + PAGE && n < MAXR {
                out[n] = (a, b);
                n += 1;
            }
        }
    };
    for d in boot.regions() {
        if !crate::efi::usable(d.typ) {
            continue;
        }
        let start = d.phys.max(low);
        let end = d.phys + d.pages * PAGE;
        if end <= start {
            continue;
        }
        if start < s1 && s0 < end {
            add(start, s0.max(start));
            add(s1.min(end), end);
        } else {
            add(start, end);
        }
    }
    n
}

/// Take over the memory map: page records, the emergency heap, then every free page.
///
/// # Safety
/// Must run once, on the boot processor, after the kernel's own page tables are active.
// SAFETY: (contract) runs once on the boot processor with the kernel's page tables – see `# Safety` above.
pub unsafe fn init(boot: &Boot) {
    let mut regions = [(0u64, 0u64); MAXR];
    let n = usable_regions(boot, &mut regions);
    let regions = &mut regions[..n];
    let (Some(lo), Some(hi)) = (regions.iter().map(|r| r.0).min(), regions.iter().map(|r| r.1).max()) else { return };
    let pages = (hi - lo) / PAGE;
    let meta_bytes = (pages * core::mem::size_of::<Meta>() as u64 + PAGE - 1) & !(PAGE - 1);
    let sum: u64 = regions.iter().map(|r| r.1 - r.0).sum();
    let emergency = (sum / 256).clamp(1 << 20, 8 << 20) & !(PAGE - 1);
    // records and emergency heap come out of the largest region
    let Some(best) = regions.iter_mut().max_by_key(|r| r.1 - r.0) else { return };
    if best.1 - best.0 < meta_bytes + emergency + (4 << 20) {
        return;
    }
    let meta = best.0 as *mut Meta;
    core::ptr::write_bytes(meta as *mut u8, 0, meta_bytes as usize);
    crate::heap::init_emergency(best.0 + meta_bytes, emergency, sum);
    best.0 += meta_bytes + emergency;
    let mut b = BUDDY.lock();
    b.meta = meta;
    b.base = lo;
    b.pages = pages;
    META[0].store(meta as u64, Ordering::Relaxed);
    META[1].store(lo, Ordering::Relaxed);
    META[2].store(pages, Ordering::Relaxed);
    for r in regions.iter() {
        b.free_range(r.0, r.1);
    }
    let total = b.free * PAGE;
    FREE_PAGES.store(b.free, Ordering::Relaxed);
    TOTAL.store(total, Ordering::Relaxed);
    REGIONS.store(n as u64, Ordering::Relaxed);
    RESERVE.store((total / 64).clamp(4 << 20, 64 << 20).min(total / 4), Ordering::Relaxed);
    drop(b);
    groups::init(total);
}

/// Bytes the kernel keeps for itself: requests with policy are refused before free memory falls
/// below this line; only forced requests (small kernel objects) may go lower.
pub fn reserve_bytes() -> u64 {
    RESERVE.load(Ordering::Relaxed)
}

fn reserve_pages() -> u64 {
    reserve_bytes() / PAGE
}

/// All memory managed by the page allocator, in bytes.
pub fn total_bytes() -> u64 {
    TOTAL.load(Ordering::Relaxed)
}

/// Free memory in bytes.
pub fn free_bytes() -> u64 {
    FREE_PAGES.load(Ordering::Relaxed) * PAGE
}

/// `n` contiguous zeroed pages for a driver (DMA: physical address = pointer), preferably below
/// 4 GiB. Forced, charged to the kernel, never given back.
pub fn alloc_pages(n: usize) -> Option<u64> {
    let a = BUDDY.lock().take(n as u64, 0, true, ST_USED, groups::ROOT)?;
    groups::charge_forced(groups::ROOT, n as u64 * PAGE);
    // SAFETY: the pages were just taken from the allocator and are identity-mapped.
    unsafe { core::ptr::write_bytes(a as *mut u8, 0, n * PAGE as usize) };
    Some(a)
}

/// One zeroed page for a process (user page or page table), charged to the current group
/// ([`crate::heap::context`]). Policy applies: `None` means refused, the reason is in
/// [`crate::heap::last_denial`].
pub fn alloc_page() -> Option<u64> {
    let a = take_page()?;
    // SAFETY: as in `alloc_pages`.
    unsafe { core::ptr::write_bytes(a as *mut u8, 0, PAGE as usize) };
    Some(a)
}

/// As [`alloc_page`], with the bytes of the user page `from` (a copy on write, `paging/cow.rs`).
pub fn alloc_copy(from: u64) -> Option<u64> {
    let a = take_page()?;
    // SAFETY: `a` was just taken from the allocator, `from` is a used page the caller maps: two
    // different whole frames, identity-mapped.
    unsafe { core::ptr::copy_nonoverlapping(from as *const u8, a as *mut u8, PAGE as usize) };
    Some(a)
}

/// A page for a process with whatever it held before: the caller fills all of it at once.
fn take_page() -> Option<u64> {
    let g = crate::heap::context();
    // (what must not fail, `heap::undo`: from the kernel reserve, like a small kernel object)
    if crate::percpu::me().undo != 0 {
        let a = BUDDY.lock().take(1, 0, false, ST_USED, g)?;
        groups::charge_forced(g, PAGE);
        return Some(a);
    }
    // tests only: a refusal injected into a marked process's system call (zuteilfehler.rs)
    if crate::zuteilfehler::jetzt() {
        return None;
    }
    if let Err(d) = groups::try_charge(g, PAGE) {
        crate::heap::note_denial(d);
        note_refused(1);
        return None;
    }
    let Some(a) = BUDDY.lock().take(1, reserve_pages(), false, ST_USED, g) else {
        groups::uncharge(g, PAGE);
        crate::heap::note_denial(Denied::Reserve);
        note_refused(1);
        return None;
    };
    Some(a)
}

/// The count of further address spaces that map the used page `pa` (`buddy::Meta`, `order`). `None`: not a
/// page of the allocator.
fn sharers(pa: u64) -> Option<&'static AtomicU8> {
    let (meta, base, pages) = (META[0].load(Ordering::Relaxed) as *mut Meta, META[1].load(Ordering::Relaxed), META[2].load(Ordering::Relaxed));
    if meta.is_null() || pa < base || (pa - base) / PAGE >= pages {
        return None;
    }
    // SAFETY: the index was checked against the array, which lives for ever. The byte belongs to those who
    // map the page as long as it is used; the allocator set it to 0 when it handed the page out and reads
    // it again once the last of them gave the page back (`release_page`).
    Some(unsafe { AtomicU8::from_ptr(core::ptr::addr_of_mut!((*meta.add(((pa - base) / PAGE) as usize)).order)) })
}

/// One more address space maps the user page `pa` (the caller's does already). `false`: as many as can be
/// counted (255 more) do – the caller makes a copy.
pub fn share_page(pa: u64) -> bool {
    sharers(pa).is_some_and(|n| n.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1)).is_ok())
}

/// Whether another address space maps the user page `pa` as well. `false` stays so while the caller maps
/// it: only somebody who maps a page shares it. (Acquire: what the last other one read, it read before.)
pub fn page_shared(pa: u64) -> bool {
    sharers(pa).is_some_and(|n| n.load(Ordering::Acquire) != 0)
}

/// An address space gives the user page `pa` back: the last one frees it.
#[track_caller]
pub fn release_page(pa: u64) {
    let left = sharers(pa).is_some_and(|n| n.fetch_update(Ordering::AcqRel, Ordering::Acquire, |v| v.checked_sub(1)).is_ok());
    if !left {
        free_page(pa);
    }
}

/// One zeroed page for the kernel's own page tables: forced.
pub fn alloc_page_kernel() -> Option<u64> {
    alloc_pages(1)
}

/// The group the used page `pa` is charged to. The caller holds the page (what it says about any other page may
/// be old).
pub fn owner(pa: u64) -> Option<u16> {
    let (meta, base, pages) = (META[0].load(Ordering::Relaxed) as *const Meta, META[1].load(Ordering::Relaxed), META[2].load(Ordering::Relaxed));
    if meta.is_null() || pa < base || (pa - base) / PAGE >= pages {
        return None;
    }
    // SAFETY: the index was checked against the array's size; the record of a used page stays as it is.
    let m = unsafe { meta.add(((pa - base) / PAGE) as usize).read() };
    (m.state == ST_USED).then_some(m.owner)
}

/// Give a page from [`alloc_page`] back.
#[track_caller]
pub fn free_page(p: u64) {
    free_run(p, 1);
}

/// `pages` contiguous pages for the kernel heap (not zeroed), charged to `owner`.
/// `policy`: apply limits and keep the reserve; otherwise forced.
pub(crate) fn alloc_run(pages: u64, owner: u16, policy: bool) -> Result<u64, Denied> {
    let bytes = pages * PAGE;
    if policy {
        groups::try_charge(owner, bytes)?;
    } else {
        groups::charge_forced(owner, bytes);
    }
    let keep = if policy { reserve_pages() } else { 0 };
    match BUDDY.lock().take(pages, keep, false, ST_USED, owner) {
        Some(a) => Ok(a),
        None => {
            groups::uncharge(owner, bytes);
            Err(Denied::Reserve)
        }
    }
}

/// Give a run from [`alloc_run`] (or a single page) back and un-charge its owner.
#[track_caller]
pub(crate) fn free_run(addr: u64, pages: u64) {
    let owner = BUDDY.lock().give(addr, pages, ST_USED);
    match owner {
        Some(g) => groups::uncharge(g, pages * PAGE),
        None => bad_free(addr, pages, "seiten"),
    }
}

/// The run of `pages` at `addr`, which stays alive meanwhile: if its group was removed, the heir has it now
/// (`heap::inherit`).
pub(crate) fn inherit_run(addr: u64, pages: u64) {
    let moved = BUDDY.lock().inherit(addr, groups::heir);
    if let Some((from, heir)) = moved {
        groups::hand_over(from, heir, pages * PAGE);
    }
}

/// A chunk for the small-object heap: `pages` pages marked with the chunk slot. Not charged (the
/// objects inside are). `keep_reserve`: do not go below the kernel reserve.
pub(crate) fn alloc_chunk(pages: u64, slot: u16, keep_reserve: bool) -> Option<u64> {
    BUDDY.lock().take(pages, if keep_reserve { reserve_pages() } else { 0 }, false, ST_HEAP, slot)
}

/// Give a heap chunk back.
#[track_caller]
pub(crate) fn free_chunk(addr: u64, pages: u64) {
    if BUDDY.lock().give(addr, pages, ST_HEAP).is_none() {
        bad_free(addr, pages, "heap");
    }
}

/// Pages for a slab of small objects, every page marked with the size class. Not charged (the
/// objects inside are).
pub(crate) fn alloc_slab(pages: u64, class: u16, keep_reserve: bool) -> Option<u64> {
    BUDDY.lock().take(pages, if keep_reserve { reserve_pages() } else { 0 }, false, ST_SLAB, class)
}

/// Give a slab back.
#[track_caller]
pub(crate) fn free_slab(addr: u64, pages: u64) {
    if BUDDY.lock().give(addr, pages, ST_SLAB).is_none() {
        bad_free(addr, pages, "slab");
    }
}

/// What the kernel heap keeps at an address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HeapPage {
    /// A chunk; the slot number.
    Chunk(u16),
    /// A slab; the size class.
    Slab(u16),
}

/// For the report of damaged memory: the page records around `addr` (state, order, owner of the
/// page before, the page itself and the two after it), read without the allocator's lock.
pub(crate) fn page_records(addr: u64) -> [(u8, u8, u16); 4] {
    let (meta, base, pages) = (META[0].load(Ordering::Relaxed) as *const Meta, META[1].load(Ordering::Relaxed), META[2].load(Ordering::Relaxed));
    let mut out = [(0xff, 0, 0); 4];
    for (i, o) in out.iter_mut().enumerate() {
        let a = (addr & !(PAGE - 1)).wrapping_add(i as u64 * PAGE).wrapping_sub(PAGE);
        if !meta.is_null() && a >= base && (a - base) / PAGE < pages {
            // SAFETY: the index was checked against the array's size; a racing change only makes the report stale.
            let m = unsafe { meta.add(((a - base) / PAGE) as usize).read() };
            *o = (m.state, m.order, m.owner);
        }
    }
    out
}

/// Whether `addr` lies in a heap chunk or a slab. Read without the allocator's lock: the record of
/// a page cannot change while an object in it is alive, and the caller holds such an object.
pub(crate) fn heap_page(addr: u64) -> Option<HeapPage> {
    let (meta, base, pages) = (META[0].load(Ordering::Relaxed) as *const Meta, META[1].load(Ordering::Relaxed), META[2].load(Ordering::Relaxed));
    if meta.is_null() || addr < base || (addr - base) / PAGE >= pages {
        return None;
    }
    // SAFETY: the index was checked against the array's size; see above for the race.
    let m = unsafe { meta.add(((addr - base) / PAGE) as usize).read() };
    match m.state {
        ST_HEAP => Some(HeapPage::Chunk(m.owner)),
        ST_SLAB => Some(HeapPage::Slab(m.owner)),
        _ => None,
    }
}

/// Every page that the page records mark as a slab, with its size class (for the report of objects a
/// removed group still holds, `heap::objects_of`). Read without the allocator's lock: the caller holds
/// the slab lock, so no slab is made or given back meanwhile.
pub(crate) fn each_slab_page(mut f: impl FnMut(u64, u16)) {
    let (meta, base, pages) = (META[0].load(Ordering::Relaxed) as *const Meta, META[1].load(Ordering::Relaxed), META[2].load(Ordering::Relaxed));
    if meta.is_null() {
        return;
    }
    for i in 0..pages {
        // SAFETY: `i` is below the array's size; a racing change only makes the report stale.
        let m = unsafe { meta.add(i as usize).read() };
        if m.state == ST_SLAB {
            f(base + i * PAGE, m.owner);
        }
    }
}

/// (total bytes, bytes held by the small-object heap, bytes used in it, regions of the memory map)
pub fn stats() -> (u64, u64, u64, u64) {
    let (chunks, slabs) = (crate::heap::small_stats(), crate::slab::stats());
    let (held, used) = (chunks.0 + slabs.0, chunks.1 + slabs.1);
    (total_bytes(), held, used, REGIONS.load(Ordering::Relaxed))
}

/// Number of frees the page allocator refused (a block that was not allocated). Must stay 0.
pub fn bad_frees() -> u64 {
    BAD_FREE.load(Ordering::Relaxed)
}
pub use crate::trybuf::{try_copy, try_reserve, try_vec, try_with_capacity};
