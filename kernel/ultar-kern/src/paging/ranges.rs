//! Ranges of an address space: what lies where (`/proc/<pid>/maps`, free for an address wish), the
//! unmapping of large ranges and the faults of the low windows over the kernel's 2-MiB pages.

use core::sync::atomic::Ordering;

use super::{big_window, nx, tab, win_window, AddrSpace, Fault, ADDR, BIG_END, HIGH_LOW, HUGE, OWN, P, U, USER_HIGH, USER_LOW, USER_LOW_END, USER_TOP, W, WIN_END, WIN_LOW};

/// Lowest address a program gets in a view of its own (as Linux' `vm.mmap_min_addr`): Windows programs map from 64 KiB on.
const OWN_LOW: u64 = 0x1_0000;

/// The window below the upper user area (start, end) that holds all of `[va, end)`, if any. The first and the third lie
/// side by side: while the third is open they are one, 1276 MiB in one piece (OFFEN-PLAN 3.16).
/// In a view of its own (`own`; with KPTI everybody's, `sicht.rs`) a program has all of them, however much memory the
/// machine has and whatever the firmware keeps there, and everything from 4 GiB on: its pages hang in that view alone.
/// Closed is only one the kernel's image lies in (with less than 1.25 GiB of memory the third), and what lies between
/// the windows below 4 GiB – a program could find the image by trying which addresses it does not get (KASLR).
pub(super) fn low_window(own: bool, va: u64, end: u64) -> Option<(u64, u64)> {
    let own = own || crate::kpti::an();
    let [big, win, high] = if own { crate::kpti::offen() } else { [big_window(), win_window(), false] };
    let first = (if own { OWN_LOW } else { USER_LOW }, if big { BIG_END } else { USER_LOW_END });
    let second = if win { (WIN_LOW, WIN_END) } else { (0, 0) };
    let third = if high { (HIGH_LOW, USER_HIGH) } else { (0, 0) };
    [first, second, third].into_iter().find(|w| va >= w.0 && end <= w.1 && va <= end)
}

/// Whether a program can lie in `[va, end)` only in a view of its own (`sicht.rs`), and the kernel can give it one.
pub fn only_own_view(va: u64, end: u64) -> bool {
    crate::kpti::bereit() && low_window(false, va, end).is_none() && low_window(true, va, end).is_some()
}

impl AddrSpace {
    /// Whether this address space has a view of its own (`sicht.rs`).
    pub fn own_view(&self) -> bool {
        self.sicht.upml4 != 0
    }

    /// The lowest address a program can have here.
    pub fn lowest(&self) -> u64 {
        if self.own_view() { OWN_LOW } else { USER_LOW }
    }

    /// The window below the upper user area that holds all of `[va, end)` in this address space, if any.
    pub fn low_window(&self, va: u64, end: u64) -> Option<(u64, u64)> {
        low_window(self.own_view(), va, end)
    }

    /// Whether user pages may lie in `[va, va + len)`: one of the windows or the upper user area.
    pub fn user_range(&self, va: u64, len: u64) -> bool {
        let Some(end) = va.checked_add(len) else { return false };
        self.low_window(va, end).is_some() || (va >= USER_HIGH && end <= USER_TOP)
    }

    /// A user access at `va` in a low window met a 2-MiB kernel page of the shared tables (present,
    /// without the user bit): the window's page is not mapped yet – a reserved range there is put in
    /// place like an absent page.
    pub fn kernel_page_at(&self, va: u64) -> bool {
        if self.low_window(va, va + 1).is_none() {
            return false;
        }
        let mut t = self.top(va);
        for sh in [39u64, 30, 21] {
            let e = tab(t)[((va >> sh) & 511) as usize];
            if e & P == 0 {
                return false;
            }
            if e & HUGE != 0 {
                return e & OWN == 0;
            }
            t = e & ADDR;
        }
        false
    }
    /// The page at `va` already allows the access (`write`, `exec`): the fault came from a stale
    /// translation of another core (a kernel page this window replaced) – nothing to do but retry.
    pub fn allows(&self, va: u64, write: bool, exec: bool) -> bool {
        let Some(e) = self.walk(va) else { return false };
        let e = *e;
        e & P != 0 && e & U != 0 && (!write || e & W != 0) && (!exec || e & nx() == 0)
    }
    /// Every range of the address space for `/proc/<pid>/maps`, sorted – reserved ranges, shared
    /// mappings and the mapped pages outside them (program image, heap, stack). Neighbours with the
    /// same rights are joined. `None`: no memory for the list.
    pub fn ranges(&self) -> Option<alloc::vec::Vec<Mapped>> {
        use crate::mem::try_reserve;
        use alloc::vec::Vec;
        let mut prim: Vec<Mapped> = Vec::new();
        let (lazy, shared) = (self.lazy.lock(), self.shared.lock());
        if !try_reserve(&mut prim, lazy.len() + shared.len()) {
            return None;
        }
        prim.extend(lazy.iter().map(|r| (r.0, r.1, r.2, r.3, false)));
        // (the first page speaks for the whole mapping; the pages of a library belong to its file, but the mapping is private)
        prim.extend(shared.iter().map(|r| {
            let e = self.walk(r.0).map_or(0, |e| *e);
            (r.0, r.1, super::cow::may_write(e), super::cow::may_execute(e), e & (OWN | super::PRIVATE_FILE) == 0)
        }));
        drop((lazy, shared));
        prim.sort_unstable_by_key(|r| r.0);
        let mut runs: Vec<(u64, u64, bool, bool)> = Vec::new();
        let high = if self.own_view() { (HIGH_LOW, USER_HIGH) } else { (0, 0) };
        for (lo, hi) in [(OWN_LOW, BIG_END), (WIN_LOW, WIN_END), high, (USER_HIGH, USER_TOP)] {
            self.page_runs(lo, hi, &mut runs)?;
        }
        // (a run is cut at most once by each of the others)
        let mut out: Vec<Mapped> = Vec::new();
        if !try_reserve(&mut out, 2 * prim.len() + runs.len()) {
            return None;
        }
        out.extend_from_slice(&prim);
        let mut j = 0;
        for (mut a, b, w, x) in runs {
            while j < prim.len() && prim[j].1 <= a {
                j += 1;
            }
            let mut k = j;
            while a < b {
                if k < prim.len() && prim[k].0 <= a {
                    a = a.max(prim[k].1);
                    k += 1;
                    continue;
                }
                let end = if k < prim.len() { b.min(prim[k].0) } else { b };
                out.push((a, end, w, x, false));
                a = end;
            }
        }
        out.sort_unstable_by_key(|r| r.0);
        out.dedup_by(|r, l| {
            let join = l.1 == r.0 && (l.2, l.3, l.4) == (r.2, r.3, r.4);
            if join {
                l.1 = r.1;
            }
            join
        });
        Some(out)
    }
    /// Runs of own, mapped user pages in `[va, end)`: (start, end, writable, executable). `None`: no memory
    /// for them.
    pub(super) fn page_runs(&self, va: u64, end: u64, out: &mut alloc::vec::Vec<(u64, u64, bool, bool)>) -> Option<()> {
        let mut a = va;
        'outer: while a < end {
            let mut t = self.top(a);
            for sh in [39u64, 30, 21] {
                let e = tab(t)[((a >> sh) & 511) as usize];
                if e & P == 0 || e & OWN == 0 || e & HUGE != 0 {
                    a = ((a >> sh) + 1) << sh;
                    continue 'outer;
                }
                t = e & ADDR;
            }
            let e = tab(t)[((a >> 12) & 511) as usize];
            if e & P != 0 && e & U != 0 && e & OWN != 0 {
                let (w, x) = (super::cow::may_write(e), super::cow::may_execute(e));
                match out.last_mut().filter(|l| l.1 == a && l.2 == w && l.3 == x) {
                    Some(l) => l.1 = a + 4096,
                    None => {
                        if !crate::mem::try_reserve(out, 1) {
                            return None;
                        }
                        out.push((a, a + 4096, w, x));
                    }
                }
            }
            a += 4096;
        }
        Some(())
    }
    /// Unmaps every page of `[va, end)`; levels without own tables are skipped whole (a 64-GiB
    /// reservation is gone in a few steps, not 16 million).
    pub fn unmap_range(&self, va: u64, end: u64) {
        let mut a = va;
        'outer: while a < end {
            let mut t = self.top(a);
            for sh in [39u64, 30, 21] {
                let e = tab(t)[((a >> sh) & 511) as usize];
                if e & P == 0 || e & OWN == 0 || e & HUGE != 0 {
                    a = ((a >> sh) + 1) << sh;
                    continue 'outer;
                }
                t = e & ADDR;
            }
            if tab(t)[((a >> 12) & 511) as usize] & P != 0 {
                self.unmap(a);
            }
            a += 4096;
        }
    }
    /// After `[va, end)` was unmapped: gives back the page tables (and page directories) of the upper user
    /// area that hold nothing any more. New mappings go upwards (`vmplace::place`), so without this every
    /// 2 MiB of address space a program ever used kept one page until the program ended (OFFEN-PLAN K-5).
    /// `next`: where the next mapping goes; its table is needed again at once and stays. The low windows
    /// share tables with the kernel and are bounded: not touched.
    /// The caller works in this address space (its table is loaded) and holds its mark.
    pub fn prune(&self, va: u64, end: u64, next: u64) {
        let (mut a, end) = (va.max(USER_HIGH), end.min(USER_TOP));
        let mut gone = [0u64; 32];
        while a < end {
            let mut n = 0;
            // two at most per step: the table and the directory it was the last one of
            while a < end && n + 2 <= gone.len() {
                a = self.unlink_empty(a, next, &mut gone, &mut n);
            }
            if n > 0 {
                // this core may still hold the way to these tables in its paging-structure caches; the
                // other cores flush before `retire` lets a page go (mark.rs)
                super::flush_all();
                for &t in &gone[..n] {
                    self.retire(t);
                }
            }
        }
    }
    /// One step of [`Self::prune`]: takes the table over `a` (and its directory) out if it is empty.
    /// Returns the address where the next step starts.
    fn unlink_empty(&self, a: u64, next: u64, gone: &mut [u64; 32], n: &mut usize) -> u64 {
        let own = |e: u64| e & P != 0 && e & OWN != 0 && e & HUGE == 0;
        let empty = |t: u64| tab(t).iter().all(|&e| e == 0);
        let after = |sh: u64| ((a >> sh) + 1) << sh;
        let l4 = tab(self.pml4)[((a >> 39) & 511) as usize];
        if !own(l4) {
            return after(39);
        }
        let l3 = &mut tab(l4 & ADDR)[((a >> 30) & 511) as usize];
        if !own(*l3) {
            return after(30);
        }
        let l2 = &mut tab(*l3 & ADDR)[((a >> 21) & 511) as usize];
        if own(*l2) && a >> 21 != next >> 21 && empty(*l2 & ADDR) {
            gone[*n] = core::mem::take(l2) & ADDR;
            *n += 1;
        }
        if *l2 == 0 && a >> 30 != next >> 30 && empty(*l3 & ADDR) {
            gone[*n] = core::mem::take(l3) & ADDR;
            *n += 1;
            return after(30);
        }
        after(21)
    }
    /// `madvise(MADV_DONTNEED/MADV_FREE)`: the own pages of `[va, end)` that came from a reserved
    /// (anonymous) range are given back; the next access finds a zeroed page as after `mmap`, as on
    /// Linux. Shared pages and private copies of a file stay as they are. Before, the call did
    /// nothing: JavaScriptCore's allocator gives memory back this way and takes it again expecting
    /// zeros (YouTube's page hung in its garbage collection, G1 16.12.2026), and the memory never
    /// went back to the system.
    pub fn drop_anonymous(&self, va: u64, end: u64) {
        let mut a = va;
        'outer: while a < end {
            let mut t = self.top(a);
            for sh in [39u64, 30, 21] {
                let e = tab(t)[((a >> sh) & 511) as usize];
                if e & P == 0 || e & OWN == 0 || e & HUGE != 0 {
                    a = ((a >> sh) + 1) << sh;
                    continue 'outer;
                }
                t = e & ADDR;
            }
            let e = tab(t)[((a >> 12) & 511) as usize];
            if e & P != 0 && e & OWN != 0 && self.reserved_rights(a).is_some() {
                self.unmap(a);
            }
            a += 4096;
        }
    }
    /// Whether nothing of this address space lies in `[va, va + len)`: no reserved range, no shared
    /// mapping, no own user page (`mmap` with an address wish or `MAP_FIXED_NOREPLACE`).
    pub fn range_free(&self, va: u64, len: u64) -> bool {
        let end = va + len;
        // above every reserved range (the usual new mapping): no search through all of them
        let below_reserved = va < self.lazy_end.load(Ordering::Relaxed);
        if below_reserved && self.lazy.lock().iter().any(|r| r.0 < end && r.1 > va) || self.has_shared(va, len) {
            return false;
        }
        !self.any_page(va, end)
    }
    /// The lowest address in `[lo, hi)` where `len` bytes are free with a page of distance to what lies
    /// before and behind; `Ok(None)`: no such gap. `Err`: no memory for the list of ranges.
    pub fn gap(&self, lo: u64, hi: u64, len: u64) -> Result<Option<u64>, i64> {
        self.gap_at(lo, hi, len, 4096, 4096, (0, 0))
    }
    /// [`Self::gap`] at a multiple of `step`, `apart` bytes away from what lies around it, and outside
    /// `closed`. One pass over what is mapped, however far apart it lies and however small the steps are.
    pub fn gap_at(&self, lo: u64, hi: u64, len: u64, step: u64, apart: u64, closed: (u64, u64)) -> Result<Option<u64>, i64> {
        let up = |a: u64| (a + step - 1) & !(step - 1);
        let mut taken: alloc::vec::Vec<(u64, u64)> = alloc::vec::Vec::new();
        {
            let (lazy, shared) = (self.lazy.lock(), self.shared.lock());
            if !crate::mem::try_reserve(&mut taken, lazy.len() + shared.len() + 1) {
                return Err(-12);
            }
            taken.extend(Some(closed).filter(|r| r.1 > lo && r.0 < hi));
            taken.extend(lazy.iter().map(|r| (r.0, r.1)).filter(|r| r.1 > lo && r.0 < hi));
            taken.extend(shared.iter().map(|r| (r.0, r.1)).filter(|r| r.1 > lo && r.0 < hi));
        }
        taken.sort_unstable();
        let (mut v, mut i) = (up(lo), 0);
        loop {
            // past every range that ends before the place or reaches into it
            while i < taken.len() && taken[i].0 < v + len + apart {
                if taken[i].1 + apart > v {
                    v = up(taken[i].1 + apart);
                }
                i += 1;
            }
            if v + len + apart > hi {
                return Ok(None);
            }
            // own pages without a range (the loader's image, private copies of files)
            match self.first_page(v, v + len + apart) {
                Some(page) => v = up(page + 4096 + apart),
                None => return Ok(Some(v)),
            }
        }
    }
    /// Rights (write, execute) of the reserved range holding `va`. A page fault mostly lands in the
    /// range of the fault before (a program touches a fresh mapping page by page), and the newest
    /// range is the last in the list: the range of the last hit is tried first, then the list from
    /// its end. Before, every fault searched the list from its start – a process with tens of
    /// thousands of ranges (grenztest's memory eater on a machine with much memory) paid for all of
    /// them on each page. The ranges do not overlap, so the order of the search changes no answer.
    pub fn reserved_rights(&self, va: u64) -> Option<(bool, bool)> {
        let l = self.lazy.lock();
        let hint = self.fault_hint.load(Ordering::Relaxed);
        if let Some(r) = l.get(hint).filter(|r| va >= r.0 && va < r.1) {
            return Some((r.2, r.3));
        }
        let (i, r) = l.iter().enumerate().rev().find(|(_, r)| va >= r.0 && va < r.1)?;
        self.fault_hint.store(i, Ordering::Relaxed);
        Some((r.2, r.3))
    }

    /// The space of a new program whose main stack ends at `top` and may grow to `room` bytes.
    pub fn with_stack(mut self, top: u64, room: u64) -> AddrSpace {
        self.stack = (top - room, top);
        self
    }

    /// The main stack grew down to `va`.
    pub fn grow_stack(&self, va: u64) -> Fault {
        self.map(va & !0xfff, true, false).map_or(Fault::NoMemory, |_| Fault::Mapped)
    }

    /// The page at `va` that a call of the process needs and that is not there: as at an access of the program
    /// itself, one of a reserved range or of the main stack – a program may name a buffer in a part of its
    /// stack that it never touched (OFFEN-PLAN 3.16: such a `read` gave `EFAULT`).
    pub(super) fn reach(&self, va: u64) -> Fault {
        match self.fault_in(va) {
            Fault::NotReserved if va >= self.stack.0 && va < self.stack.1 => self.grow_stack(va),
            r => r,
        }
    }

    /// Whether an own user page lies in `[va, end)`; tables that are absent or the kernel's are skipped
    /// a whole level at a time (a reservation of gigabytes costs a few steps).
    pub(super) fn any_page(&self, va: u64, end: u64) -> bool {
        self.first_page(va, end).is_some()
    }
    /// The lowest page in `[va, end)` that is mapped.
    fn first_page(&self, va: u64, end: u64) -> Option<u64> {
        let mut a = va;
        'outer: while a < end {
            let mut t = self.top(a);
            for sh in [39u64, 30, 21] {
                let e = tab(t)[((a >> sh) & 511) as usize];
                if e & P == 0 || e & OWN == 0 || e & HUGE != 0 {
                    a = ((a >> sh) + 1) << sh;
                    continue 'outer;
                }
                t = e & ADDR;
            }
            if tab(t)[((a >> 12) & 511) as usize] & P != 0 {
                return Some(a);
            }
            a += 4096;
        }
        None
    }
}

/// A range of an address space: start, end, writable, executable, shared.
pub type Mapped = (u64, u64, bool, bool, bool);
