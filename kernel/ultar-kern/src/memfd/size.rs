//! The size of a memory object: `ftruncate`, and a mapped file that is cut or grows.

use super::{MemObj, EBUSY, EFBIG, ENOMEM, EPERM, HOLE, MAX_BYTES, RUN_PAGES, SEAL_GROW, SEAL_SHRINK};
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

impl MemObj {
    /// Shrinking a GPU buffer to `want` pages: its runs beyond go back whole (their pages become
    /// holes); a run the new end cuts is refused.
    fn drop_runs(&self, pages: &mut [u64], want: usize) -> Result<(), i64> {
        let Some(runs) = &self.runs else { return Ok(()) };
        let mut runs = runs.lock();
        if runs.keys().any(|s| *s < want && want < s + RUN_PAGES) {
            return Err(-EBUSY);
        }
        let gone: Vec<(usize, u64)> = runs.range(want..).map(|(s, b)| (*s, *b)).collect();
        for (start, base) in gone {
            runs.remove(&start);
            pages[start..start + RUN_PAGES].fill(HOLE);
            self.count_gpu(RUN_PAGES, false);
            crate::mem::free_run(base, RUN_PAGES as u64);
        }
        Ok(())
    }

    /// `ftruncate`: grow with holes or shrink.
    pub fn set_size(&self, len: u64) -> Result<(), i64> {
        if len > MAX_BYTES {
            return Err(-EFBIG);
        }
        let mut pages = self.pages.lock();
        let now = self.size();
        let seals = self.seals();
        if len < now && seals & SEAL_SHRINK != 0 || len > now && seals & SEAL_GROW != 0 {
            return Err(-EPERM);
        }
        let want = len.div_ceil(4096) as usize;
        if want < pages.len() && self.maps.load(Ordering::SeqCst) > 0 {
            // a page another process can still reach is never given back; a file that was cut keeps such
            // pages ([`MemObj::resize`]) and grows into them again (they are zeros)
            if len < now {
                return Err(-EBUSY);
            }
            self.size.store(len, Ordering::SeqCst);
            return Ok(());
        }
        let more = want.saturating_sub(pages.len());
        if pages.try_reserve(more).is_err() {
            return Err(-ENOMEM);
        }
        if pages.len() < want {
            pages.resize(want, HOLE);
        }
        if want < pages.len() {
            self.drop_runs(&mut pages, want)?;
        }
        while pages.len() > want {
            if let Some(p) = pages.pop().filter(|p| *p != HOLE) {
                self.count_gpu(1, false);
                crate::mem::free_page(p);
            }
        }
        // the bytes of a partly used last page beyond the new end read as zero again
        if !len.is_multiple_of(4096) {
            if let Some(&last) = pages.last().filter(|p| **p != HOLE) {
                let from = (len % 4096) as usize;
                // SAFETY: `last` is a page of this object, identity-mapped in the kernel; the range lies in it.
                unsafe { core::ptr::write_bytes((last + from as u64) as *mut u8, 0, 4096 - from) };
            }
        }
        self.size.store(len, Ordering::SeqCst);
        Ok(())
    }

    /// The size of a mapped file changed (`ftruncate`, `filemap.rs`): the object has it at once, also while it
    /// is mapped. What a process still reaches behind a new end reads as zeros and is no part of the file
    /// (Linux ends a program that touches it).
    pub fn resize(&self, len: u64) -> Result<(), i64> {
        if len < self.size() {
            let pages = self.pages.lock();
            let mut from = len;
            for p in pages.iter().skip((len / 4096) as usize) {
                let off = from % 4096;
                if *p != HOLE {
                    // SAFETY: `p` is a page of this object, identity-mapped in the kernel; the range lies in it.
                    unsafe { core::ptr::write_bytes((*p + off) as *mut u8, 0, (4096 - off) as usize) };
                }
                from += 4096 - off;
            }
            self.size.store(len, Ordering::SeqCst);
            return Ok(());
        }
        self.set_size(len)
    }
}
