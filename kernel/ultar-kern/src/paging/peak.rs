//! How large an address space is and the most it was: `VmSize`, `VmPeak`, `VmRSS`, `VmHWM` in `/proc/<pid>/status` and
//! `ru_maxrss`. As in Linux the most is noted before something goes and compared with what is there when somebody asks: a
//! page that comes costs nothing here.

use super::{tab, AddrSpace, ADDR, HUGE, OWN, P};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// The counters of an address space, besides `AddrSpace::resident`.
#[derive(Default)]
pub(super) struct Peak {
    /// Most own pages at once, as far as some went since.
    pages: AtomicU64,
    /// Bytes of the reserved ranges and the shared mappings.
    ranges: AtomicU64,
    /// Own pages outside all of them: image, heap, stack, the copy of a file a program may write.
    loose: AtomicU64,
    /// Most bytes at once, as far as some went since.
    bytes: AtomicU64,
}

impl Peak {
    /// `bytes` more are reserved or mapped.
    pub(super) fn more(&self, bytes: u64) {
        self.ranges.fetch_add(bytes, Relaxed);
    }

    /// `bytes` of them go.
    pub(super) fn less(&self, bytes: u64) {
        self.bytes.fetch_max(self.size(), Relaxed);
        self.ranges.fetch_sub(bytes, Relaxed);
    }

    /// An own page goes; `before` were there.
    pub(super) fn page_goes(&self, before: u64) {
        if before > self.pages.load(Relaxed) {
            self.pages.fetch_max(before, Relaxed);
        }
    }

    /// An own page came outside every range.
    pub(super) fn loose_page(&self) {
        self.loose.fetch_add(1, Relaxed);
    }

    fn size(&self) -> u64 {
        self.ranges.load(Relaxed) + self.loose.load(Relaxed) * 4096
    }
}

impl AddrSpace {
    /// Most own pages at once (`VmHWM`).
    pub fn most_pages(&self) -> u64 {
        self.peak.pages.load(Relaxed).max(self.resident.load(Relaxed))
    }

    /// Bytes of address space in use now, and at most (`VmSize`, `VmPeak`).
    pub fn size(&self) -> (u64, u64) {
        let now = self.peak.size();
        (now, self.peak.bytes.load(Relaxed).max(now))
    }

    /// Everything in `[va, va + len)` goes, whatever it is (`munmap`, `MAP_FIXED`, a smaller heap): pages, reservations,
    /// shared mappings. `false`: nothing was changed ([`Self::unreserve`]).
    pub fn clear(&self, va: u64, len: u64) -> bool {
        let loose = self.loose_in(va, len);
        if !self.unreserve(va, len) {
            return false;
        }
        self.unmap_shared(va, len);
        self.loose_goes(loose);
        self.unmap_range(va, va + len);
        true
    }

    /// `n` own pages outside every range go, or lie in one from now on (`mremap`).
    pub fn loose_goes(&self, n: u64) {
        if n > 0 {
            self.peak.bytes.fetch_max(self.peak.size(), Relaxed);
            self.peak.loose.fetch_sub(n, Relaxed);
        }
    }

    /// Own pages of `[va, va + len)` outside every range. (Each range is looked at once: a program may have 65530, and the
    /// process table is locked meanwhile.)
    pub fn loose_in(&self, va: u64, len: u64) -> u64 {
        let end = va + len;
        let covers = |from: u64, to: u64| from <= va && to >= end;
        let one_does = self.lazy.lock().iter().any(|r| covers(r.0, r.1));
        if one_does || self.shared.lock().iter().any(|r| covers(r.0, r.1)) {
            return 0;
        }
        let inside = |from: u64, to: u64| self.own_pages(from.max(va), to.min(end));
        let lazy: u64 = self.lazy.lock().iter().map(|r| inside(r.0, r.1)).sum();
        let shared: u64 = self.shared.lock().iter().map(|r| inside(r.0, r.1)).sum();
        self.own_pages(va, end).saturating_sub(lazy + shared)
    }

    /// Own pages in `[va, end)`; tables that are absent or the kernel's are skipped a whole level at a time.
    fn own_pages(&self, va: u64, end: u64) -> u64 {
        let (mut a, mut n) = (va, 0);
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
            n += (e & P != 0 && e & OWN != 0) as u64;
            a += 4096;
        }
        n
    }

    /// The counters of a child: what is there now, and so the most it had.
    pub(super) fn count_as(&self, parent: &AddrSpace) {
        self.peak.ranges.store(parent.peak.ranges.load(Relaxed), Relaxed);
        self.peak.loose.store(parent.peak.loose.load(Relaxed), Relaxed);
    }

    /// The same program goes on in this address space: the most it had in `before` stays.
    pub fn goes_on_from(&self, before: &AddrSpace) {
        self.peak.pages.fetch_max(before.most_pages(), Relaxed);
        self.peak.bytes.fetch_max(before.size().1, Relaxed);
    }
}
