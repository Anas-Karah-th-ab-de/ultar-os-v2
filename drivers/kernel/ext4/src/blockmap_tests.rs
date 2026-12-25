//! Block maps: what is written is read back, holes take no block of numbers, a broken map ends.

use crate::blockmap::{capacity, read, Map, NUMBER_BLOCKS_MAX};
use crate::sparse::{placed, push_hole, sparse_plan};
use crate::{push_run, Runs, HOLE};
use std::collections::HashMap;

/// Writes the map over `runs` and reads it back: root, the blocks of numbers.
fn round(runs: &Runs, bs: u64) -> ([u8; 60], HashMap<u64, Vec<u8>>) {
    let map = Map::new(runs, bs).unwrap();
    let want = map.blocks();
    let mut disk = HashMap::new();
    let mut place = 1_000_000_000u64;
    let mut next = || {
        place += 1;
        Some(place)
    };
    let mut put = |b: u64, d: &[u8]| disk.insert(b, d.to_vec()).is_none().then_some(());
    let root = map.write(&mut next, &mut put).unwrap();
    assert_eq!(disk.len() as u64, want, "as many blocks as it said");
    let total: u64 = runs.iter().map(|r| r.1).sum();
    let mut get = |b: u64| disk.get(&b).cloned();
    // (a file system with just as many blocks as the file)
    let all = placed(runs).iter().map(|r| r.1).sum::<u64>() + want;
    let (data, tree) = read(&root, bs, (total, all), &mut get).unwrap();
    assert_eq!(tree.len() as u64, want);
    assert!(read(&root, bs, (total, all - 1), &mut get).is_none(), "more than there are");
    let (plan, spare) = sparse_plan(total * bs, bs, &data).unwrap();
    assert!(spare.is_empty());
    // (a hole at the very end is no run of the plan's reader, the size tells)
    let mut same = Runs::new();
    for &(s, l) in runs {
        if s == HOLE {
            push_hole(&mut same, l);
        } else {
            push_run(&mut same, s, l);
        }
    }
    assert_eq!(plan.runs, same);
    (root, disk)
}

#[test]
fn what_is_written_is_read_back() {
    for bs in [1024u64, 2048, 4096] {
        let per = bs / 4;
        // around every step: direct, one, two, three levels deep
        let (one, two) = (12 + per, 12 + per + per * per);
        for n in [1, 11, 12, 13, one - 1, one, one + 1, two - 1, two, two + 3 * per + 7] {
            let mut runs = Runs::new();
            push_run(&mut runs, 5000, n.min(77));
            if n > 77 {
                push_run(&mut runs, 9_000_000, n - 77);
            }
            round(&runs, bs);
        }
    }
}

#[test]
fn a_hole_takes_no_block_of_numbers() {
    // 4 KiB: one block far behind, all three levels lead to it and nothing else
    let mut runs = vec![(HOLE, 12 + 1024 + 1024 * 1024 + 5000), (77, 1)];
    assert_eq!(Map::new(&runs, 4096).unwrap().blocks(), 3);
    round(&runs, 4096);
    runs.insert(0, (400, 3));
    round(&runs, 4096);
    // a hole between two blocks of one block of numbers
    let (root, disk) = round(&vec![(20, 13), (HOLE, 500), (60, 2)], 4096);
    assert_eq!((disk.len(), root[56]), (1, 0));
    assert_eq!(Map::new(&[(HOLE, 100_000)], 1024).unwrap().blocks(), 0);
}

#[test]
fn many_pieces_in_any_order() {
    let mut seed = 0x9E37_79B9u64;
    let mut rnd = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for _ in 0..40 {
        let (mut runs, mut disk) = (Runs::new(), 100u64);
        for _ in 0..200 {
            let len = 1 + rnd(400);
            if rnd(4) == 0 {
                push_hole(&mut runs, len);
            } else {
                disk += 1 + rnd(50);
                push_run(&mut runs, disk, len);
                disk += len;
            }
        }
        if runs.last().is_some_and(|r| r.0 == HOLE) {
            runs.pop();
        }
        round(&runs, 1024);
        assert!(!placed(&runs).is_empty());
    }
}

#[test]
fn too_large_or_out_of_reach_is_refused() {
    assert_eq!(capacity(1024), 12 + 256 + 65536 + 16_777_216);
    assert!(Map::new(&[(HOLE, capacity(1024)), (5, 1)], 1024).is_none());
    assert!(Map::new(&[((1 << 32) - 1, 1)], 4096).is_some());
    assert!(Map::new(&[((1 << 32) - 1, 2)], 4096).is_none());
}

#[test]
fn a_map_that_names_itself_ends() {
    // every number of every block leads to block 7 again
    let root = [7u8, 0, 0, 0].repeat(15);
    let mut asked = 0u32;
    let mut get = |_| {
        asked += 1;
        Some([7u8, 0, 0, 0].repeat(1024))
    };
    assert!(read(&root, 4096, (u64::MAX, u64::MAX), &mut get).is_none());
    assert!(asked <= NUMBER_BLOCKS_MAX);
    // on a stick of 1000 blocks it ends with the first block of numbers
    asked = 0;
    let mut get = |_| {
        asked += 1;
        Some([7u8, 0, 0, 0].repeat(1024))
    };
    assert!(read(&root, 4096, (u64::MAX, 1000), &mut get).is_none());
    assert_eq!(asked, 1);
    // a block that cannot be read is no hole
    assert!(read(&root, 4096, (100, 1000), &mut |_| None).is_none());
    assert!(read(&root, 4096, (12, 1000), &mut |_| None).is_some());
}
