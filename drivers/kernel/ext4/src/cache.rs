//! A bounded cache of disk blocks with least-recently-used eviction (`OFFEN-PLAN.md` 3.12).
//!
//! The kernel keeps the metadata blocks of its ext4 file systems here – inode table blocks,
//! directory blocks, extent tree and indirect blocks – so that resolving a path does not read
//! the disk for every component. The rules that keep it equal to the disk:
//!
//! * an entry is the content of `sectors` sectors (512 bytes) from `sector` on device `dev`, read
//!   for one file system (`owner`, a number given once per mounted file system);
//! * every write to a device drops each entry that overlaps the written sectors, of every owner
//!   ([`BlockCache::written`]); a write whose place is not known drops everything
//!   ([`BlockCache::clear`]);
//! * the caller inserts what it read only while no write can run in between (the kernel holds the
//!   lock of the block devices from the read to the insert);
//! * the bytes held never exceed the limit given to [`BlockCache::new`]; the entry used longest
//!   ago goes first.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// Bytes of one sector, the unit of [`Key::sector`].
pub const SECTOR: u64 = 512;

/// Where a cached block lies. Ordered by device, then sector, so the entries a write touches are
/// one range of the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    /// Device number (the kernel's index of the block device).
    pub dev: u64,
    /// First sector of the block on the device.
    pub sector: u64,
    /// The file system the block was read for.
    pub owner: u64,
}

struct Entry {
    data: Vec<u8>,
    /// Value of the use clock at the last use; key of [`BlockCache::lru`].
    used: u64,
}

/// Counters since the start, for reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Entries held now.
    pub entries: usize,
    /// Bytes held now.
    pub bytes: usize,
    /// Looks that found the block.
    pub hits: u64,
    /// Looks that did not.
    pub misses: u64,
    /// Entries dropped because a write touched them (or everything was dropped).
    pub dropped: u64,
    /// Entries pushed out by the limit.
    pub evicted: u64,
}

/// The cache. All operations are logarithmic in the number of entries.
pub struct BlockCache {
    map: BTreeMap<Key, Entry>,
    /// Use clock → key: the first entry is the one used longest ago.
    lru: BTreeMap<u64, Key>,
    limit: usize,
    clock: u64,
    /// Most sectors of one entry held so far: how far before a written range an overlapping
    /// entry can begin.
    widest: u64,
    stats: Stats,
}

impl BlockCache {
    /// An empty cache that holds at most `limit` bytes.
    pub const fn new(limit: usize) -> BlockCache {
        BlockCache {
            map: BTreeMap::new(),
            lru: BTreeMap::new(),
            limit,
            clock: 0,
            widest: 0,
            stats: Stats {
                entries: 0,
                bytes: 0,
                hits: 0,
                misses: 0,
                dropped: 0,
                evicted: 0,
            },
        }
    }

    /// The most bytes it holds.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Counters (entries and bytes as now).
    pub fn stats(&self) -> Stats {
        Stats {
            entries: self.map.len(),
            ..self.stats
        }
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Runs `f` on the cached block at `key` and marks it as just used; `None`: not cached.
    pub fn get<R>(&mut self, key: Key, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let now = self.clock + 1;
        let Some(e) = self.map.get_mut(&key) else {
            self.stats.misses += 1;
            return None;
        };
        self.clock = now;
        self.lru.remove(&e.used);
        e.used = now;
        self.lru.insert(now, key);
        self.stats.hits += 1;
        Some(f(&e.data))
    }

    /// Whether `key` is cached (does not count as a use).
    pub fn contains(&self, key: Key) -> bool {
        self.map.contains_key(&key)
    }

    /// Keeps `data` (a whole number of sectors) as the block at `key`, in place of what was
    /// there, and pushes out the entries used longest ago while more than the limit is held. A
    /// block larger than the limit, or not a whole number of sectors, is not kept.
    pub fn insert(&mut self, key: Key, data: Vec<u8>) {
        let len = data.len();
        if len == 0 || len > self.limit || !(len as u64).is_multiple_of(SECTOR) {
            return;
        }
        self.remove(key);
        while self.stats.bytes + len > self.limit {
            let Some((_, old)) = self.lru.pop_first() else {
                break;
            };
            if let Some(e) = self.map.remove(&old) {
                self.stats.bytes -= e.data.len();
                self.stats.evicted += 1;
            }
        }
        let used = self.tick();
        self.widest = self.widest.max(len as u64 / SECTOR);
        self.stats.bytes += len;
        self.lru.insert(used, key);
        self.map.insert(key, Entry { data, used });
    }

    fn remove(&mut self, key: Key) -> bool {
        match self.map.remove(&key) {
            Some(e) => {
                self.lru.remove(&e.used);
                self.stats.bytes -= e.data.len();
                true
            }
            None => false,
        }
    }

    /// `count` sectors from `sector` on device `dev` were (or are about to be) written: drops
    /// every entry, of any owner, that overlaps them.
    pub fn written(&mut self, dev: u64, sector: u64, count: u64) {
        if count == 0 || self.map.is_empty() {
            return;
        }
        let end = sector.saturating_add(count);
        let from = Key {
            dev,
            sector: sector.saturating_sub(self.widest.saturating_sub(1)),
            owner: 0,
        };
        let to = Key {
            dev,
            sector: end,
            owner: 0,
        };
        let hit: Vec<Key> = self
            .map
            .range(from..to)
            .filter(|(k, e)| k.sector.saturating_add(e.data.len() as u64 / SECTOR) > sector)
            .map(|(k, _)| *k)
            .collect();
        for k in hit {
            if self.remove(k) {
                self.stats.dropped += 1;
            }
        }
    }

    /// Drops the entries of one file system (it is unmounted).
    pub fn drop_owner(&mut self, owner: u64) {
        let hit: Vec<Key> = self
            .map
            .keys()
            .filter(|k| k.owner == owner)
            .copied()
            .collect();
        for k in hit {
            self.remove(k);
        }
    }

    /// Drops everything (a write whose place is not known).
    pub fn clear(&mut self) {
        self.stats.dropped += self.map.len() as u64;
        self.map.clear();
        self.lru.clear();
        self.stats.bytes = 0;
    }
}
