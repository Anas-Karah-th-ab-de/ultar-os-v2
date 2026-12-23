//! Blocks of files that somebody reads by their place on the disk (`bigfile.rs`, `spool.rs`): when such a
//! file is replaced, cut or removed meanwhile, its blocks are free on the disk at once – a power cut
//! leaves nothing taken without an owner –, but nobody gets them before the last reader is done. Before,
//! a program that read a large file saw what somebody else had written into the blocks since.

use super::Ext4;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

/// Held as long as this lives. Letting go takes no lock: it may happen wherever a descriptor closes.
pub type Hold = Arc<()>;

/// The runs of every reader.
#[derive(Default)]
pub(super) struct Held(spin::Mutex<Vec<Reader>>);

/// Gone when nobody has its [`Hold`] any more; its runs of blocks.
type Reader = (Weak<()>, Vec<(u64, u64)>);

impl Ext4 {
    /// Keeps the blocks of `runs` from being given to anybody while the answer lives.
    pub fn hold(&self, runs: impl Iterator<Item = (u64, u64)>) -> Hold {
        // the table is the file system's, not the reader's
        crate::heap::kernel(|| {
            let hold = Arc::new(());
            self.held.0.lock().push((Arc::downgrade(&hold), runs.collect()));
            hold
        })
    }

    /// Forgets the readers that are done (their blocks are found again) and tells how many blocks the
    /// others hold, free or not.
    pub(super) fn held_by_readers(&self) -> u64 {
        let mut lowest = u64::MAX;
        let mut blocks = 0;
        self.held.0.lock().retain(|(reader, runs)| {
            let reads = reader.strong_count() > 0;
            if reads {
                blocks += runs.iter().map(|r| r.1).sum::<u64>();
            } else {
                lowest = runs.iter().map(|r| r.0).fold(lowest, u64::min);
            }
            reads
        });
        self.alloc_from.fetch_min(lowest, Ordering::Relaxed);
        blocks
    }

    /// Marks in `scan`, the bits of the blocks from `start` on, those that readers hold.
    pub(super) fn mark_held(&self, start: u64, scan: &mut [u8]) {
        let end = start + scan.len() as u64 * 8;
        for (_, runs) in self.held.0.lock().iter() {
            for &(from, len) in runs.iter().filter(|r| r.0 < end && r.0 + r.1 > start) {
                for b in from.max(start)..(from + len).min(end) {
                    scan[((b - start) / 8) as usize] |= 1 << ((b - start) % 8);
                }
            }
        }
    }
}
