//! Cache of data blocks that were already checked against the hash tree.
//!
//! The kernel reads a file whole on every `open` and every `execve` (the service manager's
//! launcher, `/sbin/ultar-init`, once per service start). Without this cache every such read
//! hashed every 4 KiB block again – under QEMU without KVM about 15 MB/s, with the lock of the
//! block devices held. A block that passed [`crate::tree::Verifier::verify`] is kept here
//! (memory is trusted, as the page cache in front of Linux's dm-verity) and handed out without a
//! second read or hash. Only checked blocks are ever inserted (the caller's duty: it inserts after
//! a successful check), the cache never grows beyond its capacity, and the block that was not used
//! for the longest round of the clock goes first (CLOCK, second chance: O(1) on a hit).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::tree::BLOCK;

struct Slot {
    block: u64,
    data: Vec<u8>,
    used: bool,
}

/// Counters for `/proc/ultar/verity`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Blocks answered from the cache (no read, no hash).
    pub hits: u64,
    /// Blocks that had to be read and checked.
    pub misses: u64,
    /// Blocks held now.
    pub held: u64,
}

/// Checked data blocks by block number, at most `capacity` of them ([`BLOCK`] bytes each).
pub struct DataCache {
    capacity: usize,
    slots: Vec<Slot>,
    index: BTreeMap<u64, usize>,
    hand: usize,
    stats: CacheStats,
}

impl DataCache {
    /// An empty cache for at most `capacity` blocks (0: caches nothing).
    pub const fn new(capacity: usize) -> Self {
        Self {
            capacity,
            slots: Vec::new(),
            index: BTreeMap::new(),
            hand: 0,
            stats: CacheStats {
                hits: 0,
                misses: 0,
                held: 0,
            },
        }
    }

    /// Copies block `block` into `out` ([`BLOCK`] bytes) if it is held; counts a hit or a miss.
    pub fn get(&mut self, block: u64, out: &mut [u8]) -> bool {
        let found = match self.index.get(&block).and_then(|&i| self.slots.get_mut(i)) {
            Some(slot) if out.len() == slot.data.len() => {
                out.copy_from_slice(&slot.data);
                slot.used = true;
                true
            }
            _ => false,
        };
        if found {
            self.stats.hits += 1;
        } else {
            self.stats.misses += 1;
        }
        found
    }

    /// Keeps the checked block `block` (`data`: exactly [`BLOCK`] bytes). Below the capacity a new
    /// buffer comes from `fresh` (`None`: no memory – nothing is kept); at the capacity the buffer
    /// of the block that goes is reused.
    pub fn insert(&mut self, block: u64, data: &[u8], fresh: impl FnOnce() -> Option<Vec<u8>>) {
        if data.len() != BLOCK || self.capacity == 0 {
            return;
        }
        if let Some(slot) = self.index.get(&block).and_then(|&i| self.slots.get_mut(i)) {
            slot.data.copy_from_slice(data);
            slot.used = true;
            return;
        }
        if self.slots.len() < self.capacity {
            let Some(mut buf) = fresh() else { return };
            if buf.len() != BLOCK {
                return;
            }
            buf.copy_from_slice(data);
            self.index.insert(block, self.slots.len());
            self.slots.push(Slot {
                block,
                data: buf,
                used: false,
            });
            self.stats.held = self.slots.len() as u64;
            return;
        }
        // the clock: a used slot gets a second chance (its mark is cleared), the first unused goes
        let n = self.slots.len();
        for _ in 0..2 * n {
            let i = self.hand % n;
            self.hand = (i + 1) % n;
            let Some(slot) = self.slots.get_mut(i) else {
                return;
            };
            if slot.used {
                slot.used = false;
                continue;
            }
            self.index.remove(&slot.block);
            slot.block = block;
            slot.data.copy_from_slice(data);
            self.index.insert(block, i);
            return;
        }
    }

    /// The counters so far.
    pub fn stats(&self) -> CacheStats {
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(v: u8) -> Vec<u8> {
        alloc::vec![v; BLOCK]
    }

    fn fresh() -> Option<Vec<u8>> {
        Some(alloc::vec![0; BLOCK])
    }

    #[test]
    fn a_kept_block_comes_back_and_an_unknown_one_is_a_miss() {
        let mut c = DataCache::new(4);
        let mut out = block(0);
        assert!(!c.get(7, &mut out));
        c.insert(7, &block(7), fresh);
        assert!(c.get(7, &mut out));
        assert_eq!(out, block(7));
        assert_eq!(
            c.stats(),
            CacheStats {
                hits: 1,
                misses: 1,
                held: 1
            }
        );
    }

    #[test]
    fn the_capacity_holds_and_a_used_block_survives_the_clock() {
        let mut c = DataCache::new(3);
        for b in 0..3u64 {
            c.insert(b, &block(b as u8), fresh);
        }
        let mut out = block(0);
        // block 0 used again: the next insert takes block 1 (unused), not block 0
        assert!(c.get(0, &mut out));
        c.insert(10, &block(10), || panic!("no new buffer at the capacity"));
        assert_eq!(c.stats().held, 3);
        assert!(c.get(0, &mut out));
        assert!(!c.get(1, &mut out));
        assert!(c.get(10, &mut out));
        assert_eq!(out, block(10));
        assert!(c.get(2, &mut out));
    }

    #[test]
    fn without_memory_or_capacity_nothing_is_kept() {
        let mut c = DataCache::new(2);
        c.insert(1, &block(1), || None);
        let mut out = block(0);
        assert!(!c.get(1, &mut out));
        let mut none = DataCache::new(0);
        none.insert(1, &block(1), fresh);
        assert!(!none.get(1, &mut out));
        // a wrong length is never kept
        c.insert(2, &[1u8; 16], fresh);
        assert!(!c.get(2, &mut out));
    }

    #[test]
    fn inserting_a_held_block_again_replaces_its_content() {
        let mut c = DataCache::new(2);
        c.insert(5, &block(1), fresh);
        c.insert(5, &block(2), || {
            panic!("no second buffer for the same block")
        });
        let mut out = block(0);
        assert!(c.get(5, &mut out));
        assert_eq!(out, block(2));
        assert_eq!(c.stats().held, 1);
    }
}
