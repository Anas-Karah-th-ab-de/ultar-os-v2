//! Tests of the block cache (`cache.rs`).

use crate::cache::{BlockCache, Key};
use alloc::vec;

fn key(dev: u64, sector: u64, owner: u64) -> Key {
    Key { dev, sector, owner }
}

fn block(fill: u8) -> alloc::vec::Vec<u8> {
    vec![fill; 4096]
}

#[test]
fn hit_after_insert_and_miss_before() {
    let mut c = BlockCache::new(1 << 20);
    assert_eq!(c.get(key(0, 8, 1), |d| d[0]), None);
    c.insert(key(0, 8, 1), block(7));
    assert_eq!(c.get(key(0, 8, 1), |d| (d[0], d.len())), Some((7, 4096)));
    // another owner or device does not see it
    assert_eq!(c.get(key(0, 8, 2), |d| d[0]), None);
    assert_eq!(c.get(key(1, 8, 1), |d| d[0]), None);
    let s = c.stats();
    assert_eq!((s.hits, s.misses, s.entries, s.bytes), (1, 3, 1, 4096));
}

#[test]
fn insert_replaces() {
    let mut c = BlockCache::new(1 << 20);
    c.insert(key(0, 8, 1), block(1));
    c.insert(key(0, 8, 1), block(2));
    assert_eq!(c.get(key(0, 8, 1), |d| d[0]), Some(2));
    assert_eq!(c.stats().bytes, 4096);
}

#[test]
fn limit_holds_and_least_recently_used_goes() {
    let mut c = BlockCache::new(3 * 4096);
    for s in 0..3 {
        c.insert(key(0, s * 8, 1), block(s as u8));
    }
    // block 0 used now: block 1 is the oldest
    assert!(c.get(key(0, 0, 1), |_| ()).is_some());
    c.insert(key(0, 24, 1), block(3));
    assert!(c.contains(key(0, 0, 1)));
    assert!(!c.contains(key(0, 8, 1)));
    assert!(c.contains(key(0, 16, 1)));
    assert!(c.contains(key(0, 24, 1)));
    let s = c.stats();
    assert_eq!((s.entries, s.bytes, s.evicted), (3, 3 * 4096, 1));
    // many more inserts never exceed the limit
    for s in 100..200 {
        c.insert(key(0, s * 8, 1), block(0));
        assert!(c.stats().bytes <= c.limit());
    }
}

#[test]
fn too_large_or_uneven_is_not_kept() {
    let mut c = BlockCache::new(4096);
    c.insert(key(0, 0, 1), vec![0; 8192]);
    c.insert(key(0, 0, 1), vec![0; 100]);
    c.insert(key(0, 0, 1), vec![]);
    assert_eq!(c.stats().entries, 0);
}

#[test]
fn write_drops_exactly_the_overlapping_entries() {
    let mut c = BlockCache::new(1 << 20);
    // 4 KiB blocks at sectors 0, 8, 16, 24 of device 0; one at 8 on device 1
    for s in [0, 8, 16, 24] {
        c.insert(key(0, s, 1), block(1));
    }
    c.insert(key(1, 8, 1), block(1));
    // one sector inside the second block
    c.written(0, 13, 1);
    assert!(c.contains(key(0, 0, 1)));
    assert!(!c.contains(key(0, 8, 1)));
    assert!(c.contains(key(0, 16, 1)));
    assert!(c.contains(key(1, 8, 1)));
    // a range that touches the last sector of block 16 and the first of block 24
    c.written(0, 23, 2);
    assert!(!c.contains(key(0, 16, 1)));
    assert!(!c.contains(key(0, 24, 1)));
    assert!(c.contains(key(0, 0, 1)));
    // ending right before a block does not touch it
    c.written(0, 100, 0);
    c.written(0, 4, 4);
    assert!(!c.contains(key(0, 0, 1)));
    assert_eq!(c.stats().dropped, 4);
}

#[test]
fn write_drops_every_owner_and_mixed_block_sizes() {
    let mut c = BlockCache::new(1 << 20);
    // two file systems over the same sectors (a remount), 1 KiB and 4 KiB blocks
    c.insert(key(0, 64, 1), vec![0; 1024]);
    c.insert(key(0, 64, 2), block(0));
    c.insert(key(0, 70, 2), vec![0; 1024]);
    c.written(0, 71, 1);
    assert!(c.contains(key(0, 64, 1))); // 64..66
    assert!(!c.contains(key(0, 64, 2))); // 64..72
    assert!(!c.contains(key(0, 70, 2))); // 70..72
                                         // a large write over all of it
    c.insert(key(0, 64, 2), block(0));
    c.written(0, 0, 1 << 20);
    assert_eq!(c.stats().entries, 0);
    assert_eq!(c.stats().bytes, 0);
}

#[test]
fn drop_owner_and_clear() {
    let mut c = BlockCache::new(1 << 20);
    c.insert(key(0, 0, 1), block(0));
    c.insert(key(0, 8, 2), block(0));
    c.drop_owner(1);
    assert!(!c.contains(key(0, 0, 1)));
    assert!(c.contains(key(0, 8, 2)));
    c.clear();
    assert_eq!(c.stats().entries, 0);
    assert_eq!(c.stats().bytes, 0);
    // the cache is usable afterwards and the clock order still holds
    c.insert(key(0, 0, 3), block(5));
    assert_eq!(c.get(key(0, 0, 3), |d| d[0]), Some(5));
}

#[test]
fn write_at_sector_zero_and_huge_ranges_do_not_overflow() {
    let mut c = BlockCache::new(1 << 20);
    c.insert(key(0, u64::MAX - 8, 1), block(0));
    c.written(0, u64::MAX - 1, 10);
    assert!(!c.contains(key(0, u64::MAX - 8, 1)));
    c.insert(key(0, 0, 1), block(0));
    c.written(0, 0, 1);
    assert_eq!(c.stats().entries, 0);
}
