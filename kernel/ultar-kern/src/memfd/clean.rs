//! The pages of disk files that only pass through memory: how many a reader keeps, and what goes when memory is
//! short (`groups/reclaim.rs`).

use super::{MemObj, HOLE, SEAL_WRITE};
use core::sync::atomic::{AtomicU64, Ordering};

/// Pages a small read of a disk file takes along (512 KiB).
const AHEAD: usize = 128;
/// Bytes of a disk file that is only read, not mapped, that stay in memory in any case.
const PASSING: u64 = 64 << 20;
/// Pages in memory of the disk files that are open for reading only ([`MemObj::from_source`]).
static CLEAN: AtomicU64 = AtomicU64::new(0);

/// See [`CLEAN`].
pub fn clean_pages() -> u64 {
    CLEAN.load(Ordering::Relaxed)
}

impl MemObj {
    /// Before a read of the pages `first..last` of a disk file: a small read takes the pages behind it along, and a file
    /// that only passes through (a film, a copy; nothing maps it) does not stay in memory whole – when its
    /// pages hold more than a quarter of the free memory ([`PASSING`] at least), or more than the reader's
    /// group has left below its `memory.max`, they go again. Without the second bound the update service
    /// (96 MiB) got no bundle of real size off a stick on a machine with 96 GiB (device G1, 23.12.2026).
    /// Any hole counts, not only the first page: whoever reads on from the middle of a page finds that one there.
    pub(super) fn make_room(&self, pages: &mut [u64], first: usize, last: usize) {
        let Some(at) = (first..last.min(pages.len())).find(|k| pages[*k] == HOLE) else { return };
        // only what the disk still has: never the pages of a file open for writing. A mapping counts itself
        // before it asks for pages (`Backing::of`), and that waits for the lock held here
        let clean = self.passes() && self.maps.load(Ordering::SeqCst) == 0;
        let most = PASSING.max(crate::mem::free_bytes() / 4).min(crate::groups::room(crate::heap::context())) / 4096;
        if clean && self.read_ahead.load(Ordering::Relaxed) > most {
            for p in pages.iter_mut().filter(|p| **p != HOLE) {
                crate::mem::free_page(core::mem::replace(p, HOLE));
            }
            self.gone(self.read_ahead.load(Ordering::Relaxed));
        }
        // (an error or refused memory here is the read's own to report)
        let _ = self.fill(pages, at, AHEAD.min(pages.len() - at));
    }

    /// The pages that a removed group brought in, and the list of them, belong to its parent group from now on
    /// (`groups::settle`). An object somebody is at right now is left out: the next group that goes takes it along.
    pub fn inherit(&self) {
        let Some(pages) = self.pages.try_lock() else { return };
        crate::heap::inherit::room(pages.as_ptr(), pages.capacity());
        pages.iter().filter(|p| **p != HOLE).for_each(|p| crate::mem::inherit_run(*p, 1));
    }

    /// Gives back up to `most` pages that a disk still has: of a file open for reading only that no program has
    /// mapped, if they are charged to a group `of` names (`groups/reclaim.rs`). How many.
    pub fn give_back(&self, most: usize, of: &dyn Fn(u16) -> bool) -> usize {
        // (a mapping counts itself before it asks for pages, and that waits for the lock held here; whoever
        // reads the file right now holds it: those pages are in use)
        let Some(mut pages) = self.pages.try_lock() else { return 0 };
        if !self.passes() || self.map_count() != 0 || self.read_ahead.load(Ordering::Relaxed) == 0 {
            return 0;
        }
        let mut n = 0;
        for p in pages.iter_mut().filter(|p| **p != HOLE && crate::mem::owner(**p).is_some_and(of)).take(most) {
            crate::mem::free_page(core::mem::replace(p, HOLE));
            n += 1;
        }
        self.gone(n as u64);
        n
    }

    /// Whether this is a file of a disk open for reading only: what its pages hold, the disk holds too.
    pub fn passes(&self) -> bool {
        self.source.is_some() && self.seals() & SEAL_WRITE != 0
    }

    /// A page came from the disk.
    pub(super) fn came(&self) {
        self.read_ahead.fetch_add(1, Ordering::Relaxed);
        CLEAN.fetch_add(self.passes() as u64, Ordering::Relaxed);
    }

    /// `n` pages that came from the disk went again.
    pub(super) fn gone(&self, n: u64) {
        self.read_ahead.fetch_sub(n, Ordering::Relaxed);
        CLEAN.fetch_sub(if self.passes() { n } else { 0 }, Ordering::Relaxed);
    }
}
