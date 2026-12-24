//! Host tests: block boundaries, merging, refusals.

use super::*;

fn ext(file_block: u64, disk_block: u64, blocks: u64) -> Extent {
    Extent { file_block, disk_block, blocks, uninit: false }
}

#[test]
fn plan_of_a_file_that_ends_on_a_block_boundary() {
    let plan = append_plan(3 * 4096, 4096, &[ext(0, 100, 3)]).expect("plan");
    assert_eq!(plan.runs, vec![(100, 3)]);
    assert_eq!((plan.blocks, plan.tail_block, plan.tail_bytes), (3, None, 0));
}

#[test]
fn plan_names_the_partly_filled_last_block() {
    // 2 blocks and 5 bytes in two extents given out of order
    let plan = append_plan(2 * 4096 + 5, 4096, &[ext(2, 500, 1), ext(0, 100, 2)]).expect("plan");
    assert_eq!(plan.runs, vec![(100, 2), (500, 1)]);
    assert_eq!((plan.blocks, plan.tail_block, plan.tail_bytes), (3, Some(500), 5));
    // one byte short of a full block, 1 KiB blocks
    let plan = append_plan(1023, 1024, &[ext(0, 7, 1)]).expect("plan");
    assert_eq!((plan.tail_block, plan.tail_bytes), (Some(7), 1023));
}

#[test]
fn plan_of_an_empty_file() {
    let plan = append_plan(0, 4096, &[]).expect("plan");
    assert!(plan.runs.is_empty());
    assert_eq!((plan.blocks, plan.tail_block), (0, None));
}

#[test]
fn plan_joins_neighbours_up_to_the_extent_limit() {
    let plan = append_plan(40000 * 4096, 4096, &[ext(0, 1000, 30000), ext(30000, 31000, 10000)]).expect("plan");
    assert_eq!(plan.runs, vec![(1000, EXTENT_MAX), (1000 + EXTENT_MAX, 40000 - EXTENT_MAX)]);
    assert_eq!(plan.runs.iter().map(|r| r.1).sum::<u64>(), 40000);
}

#[test]
fn plan_refuses_what_cannot_grow_in_place() {
    // a hole in the middle, a hole at the end, a hole at the start
    assert_eq!(append_plan(4 * 4096, 4096, &[ext(0, 10, 1), ext(2, 20, 2)]), Err(Refused::Hole));
    assert_eq!(append_plan(4 * 4096, 4096, &[ext(0, 10, 3)]), Err(Refused::Hole));
    assert_eq!(append_plan(4 * 4096, 4096, &[ext(1, 10, 3)]), Err(Refused::Hole));
    // blocks beyond the size (fallocate with KEEP_SIZE), overlapping extents
    assert_eq!(append_plan(4096, 4096, &[ext(0, 10, 2)]), Err(Refused::Beyond));
    assert_eq!(append_plan(3 * 4096, 4096, &[ext(0, 10, 2), ext(1, 30, 2)]), Err(Refused::Beyond));
    // allocated, not written
    let unwritten = Extent { file_block: 0, disk_block: 10, blocks: 1, uninit: true };
    assert_eq!(append_plan(4096, 4096, &[unwritten]), Err(Refused::Uninit));
    assert_eq!(append_plan(4096, 0, &[ext(0, 10, 1)]), Err(Refused::Invalid));
    assert_eq!(append_plan(4096, 4096, &[ext(0, 10, 0)]), Err(Refused::Invalid));
}

#[test]
fn push_run_extends_splits_and_starts_anew() {
    let mut runs = vec![(100, 10)];
    push_run(&mut runs, 110, 5);
    assert_eq!(runs, vec![(100, 15)]);
    push_run(&mut runs, 200, 5);
    assert_eq!(runs, vec![(100, 15), (200, 5)]);
    // a full extent is not extended; a long piece is cut
    let mut runs = vec![(0, EXTENT_MAX)];
    push_run(&mut runs, EXTENT_MAX, 2 * EXTENT_MAX + 1);
    assert_eq!(runs, vec![(0, EXTENT_MAX), (EXTENT_MAX, EXTENT_MAX), (2 * EXTENT_MAX, EXTENT_MAX), (3 * EXTENT_MAX, 1)]);
    let mut runs = vec![(0, EXTENT_MAX - 1)];
    push_run(&mut runs, EXTENT_MAX - 1, 3);
    assert_eq!(runs, vec![(0, EXTENT_MAX), (EXTENT_MAX, 2)]);
    let mut runs = Vec::new();
    push_run(&mut runs, 5, 0);
    assert!(runs.is_empty());
}

#[test]
fn map_blocks_across_runs() {
    let runs = [(100, 4), (500, 2), (900, 10)];
    assert_eq!(map_blocks(&runs, 0, 4), Some(vec![(100, 4)]));
    assert_eq!(map_blocks(&runs, 3, 4), Some(vec![(103, 1), (500, 2), (900, 1)]));
    assert_eq!(map_blocks(&runs, 4, 2), Some(vec![(500, 2)]));
    assert_eq!(map_blocks(&runs, 15, 1), Some(vec![(909, 1)]));
    assert_eq!(map_blocks(&runs, 0, 16), Some(vec![(100, 4), (500, 2), (900, 10)]));
    assert_eq!(map_blocks(&runs, 5, 0), Some(vec![]));
    // beyond the file
    assert_eq!(map_blocks(&runs, 15, 2), None);
    assert_eq!(map_blocks(&runs, 16, 1), None);
    assert_eq!(map_blocks(&runs, u64::MAX, 2), None);
    assert_eq!(map_blocks(&[], 0, 1), None);
}

#[test]
fn span_at_block_boundaries() {
    assert_eq!(span(0, 4096, 4096), Some((0, 1, 0)));
    assert_eq!(span(0, 4097, 4096), Some((0, 2, 0)));
    assert_eq!(span(4095, 1, 4096), Some((0, 1, 4095)));
    assert_eq!(span(4095, 2, 4096), Some((0, 2, 4095)));
    assert_eq!(span(4096, 1, 4096), Some((1, 1, 0)));
    assert_eq!(span(5000, 10000, 1024), Some((4, 11, 904)));
    assert_eq!(span(7, 0, 4096), None);
    assert_eq!(span(7, 1, 0), None);
    assert_eq!(span(u64::MAX, 2, 4096), None);
}

#[test]
fn new_runs_are_what_follows_the_kept_blocks() {
    let runs = [(100, 4), (500, 6)];
    assert_eq!(new_runs(&runs, 0), vec![(100, 4), (500, 6)]);
    assert_eq!(new_runs(&runs, 4), vec![(500, 6)]);
    // the last old run was extended by new neighbours
    assert_eq!(new_runs(&runs, 6), vec![(502, 4)]);
    assert_eq!(new_runs(&runs, 2), vec![(102, 2), (500, 6)]);
    assert!(new_runs(&runs, 10).is_empty());
    assert!(new_runs(&runs, 99).is_empty());
}

#[test]
fn a_grown_file_maps_old_and_new_blocks() {
    // 2 blocks and 100 bytes; 3 new blocks follow the old ones on the disk, 2 more lie elsewhere
    let mut plan = append_plan(2 * 4096 + 100, 4096, &[ext(0, 100, 3)]).expect("plan");
    push_run(&mut plan.runs, 103, 3);
    push_run(&mut plan.runs, 700, 2);
    assert_eq!(plan.runs, vec![(100, 6), (700, 2)]);
    assert_eq!(new_runs(&plan.runs, plan.blocks), vec![(103, 3), (700, 2)]);
    let (first, count, skip) = span(2 * 4096 + 50, 4 * 4096, 4096).expect("span");
    assert_eq!((first, count, skip), (2, 5, 50));
    assert_eq!(map_blocks(&plan.runs, first, count), Some(vec![(102, 4), (700, 1)]));
}

#[test]
fn an_extent_tree_grows_as_deep_as_its_entries_need() {
    // 4 KiB blocks: 340 entries per block, 4 in the inode
    assert_eq!(extent_levels(0, 340, 4, 5, 1024), Some(vec![]));
    assert_eq!(extent_levels(4, 340, 4, 5, 1024), Some(vec![]));
    assert_eq!(extent_levels(5, 340, 4, 5, 1024), Some(vec![1]));
    assert_eq!(extent_levels(4 * 340, 340, 4, 5, 1024), Some(vec![4]));
    assert_eq!(extent_levels(4 * 340 + 1, 340, 4, 5, 1024), Some(vec![5, 1]));
    // 1 KiB blocks: 84 per block; depth 2 ends at 4 * 84 leaves, depth 3 follows (it was refused)
    assert_eq!(extent_levels(4 * 84 * 84, 84, 4, 5, 1024), Some(vec![336, 4]));
    assert_eq!(extent_levels(4 * 84 * 84 + 1, 84, 4, 5, 1024), Some(vec![337, 5, 1]));
    assert_eq!(extent_levels(30_000, 84, 4, 5, 1024), Some(vec![358, 5, 1]));
}

#[test]
fn an_extent_tree_stays_inside_what_the_reader_walks() {
    // 4 KiB blocks: 1021 leaves need 4 index blocks: 1025 blocks, one more than the reader reads
    assert_eq!(extent_levels(1020 * 340, 340, 4, 5, 1024), Some(vec![1020, 3]));
    assert_eq!(extent_levels(1021 * 340, 340, 4, 5, 1024), None);
    // depth limit: 2 entries per block need many levels
    assert_eq!(extent_levels(64, 2, 4, 5, 1 << 20), Some(vec![32, 16, 8, 4]));
    assert_eq!(extent_levels(65, 2, 4, 5, 1 << 20), Some(vec![33, 17, 9, 5, 3]));
    assert_eq!(extent_levels(129, 2, 4, 5, 1 << 20), None);
    // nonsense geometry
    assert_eq!(extent_levels(10, 1, 4, 5, 1024), None);
    assert_eq!(extent_levels(10, 340, 0, 5, 1024), None);
}

fn geometry(meta: Option<u64>, backups: Option<[u64; 2]>) -> Geometry {
    Geometry { block_size: 1024, first_data: 1, blocks_per_group: 8192, desc_per_block: 16, desc_blocks: 3, reserved_gdt: 0, sparse_super: true, backups, first_meta_bg: meta }
}

#[test]
fn superblock_backups_of_sparse_super_and_sparse_super2() {
    let g = geometry(None, None);
    let with: Vec<u64> = (0..60).filter(|&n| g.has_super(n)).collect();
    assert_eq!(with, vec![0, 1, 3, 5, 7, 9, 25, 27, 49]);
    let g2 = geometry(None, Some([1, 39]));
    let with: Vec<u64> = (0..60).filter(|&n| g2.has_super(n)).collect();
    assert_eq!(with, vec![0, 1, 39]);
    assert!(!geometry(None, Some([0, 0])).has_super(1));
}

#[test]
fn descriptor_blocks_with_and_without_meta_bg() {
    // classic: right after the superblock
    let g = geometry(None, None);
    assert_eq!((g.desc_block(0), g.desc_block(2)), (2, 4));
    assert_eq!(g.overhead(3), vec![(3 * 8192 + 1, 1), (3 * 8192 + 2, 3)]);
    assert_eq!(g.overhead(2), vec![]);
    // meta_bg from block 0: descriptor block n in the first group of meta group n (after its superblock)
    let m = geometry(Some(0), None);
    assert_eq!(m.desc_block(0), 2);
    assert_eq!(m.desc_block(1), 16 * 8192 + 1);
    assert_eq!(m.desc_block(2), 32 * 8192 + 1);
    // a superblock backup comes first (group 49 = 7², meta group 3 starts at 48: no; group 0: yes)
    assert_eq!(geometry(Some(0), None).desc_block(0), 2);
    // a meta group keeps its descriptor block in its first, second and last group
    let s = |g: u64| g * 8192 + 1;
    assert_eq!(m.overhead(16), vec![(s(16), 1)]);
    assert_eq!(m.overhead(17), vec![(s(17), 1)]);
    assert_eq!(m.overhead(31), vec![(s(31), 1)]);
    assert_eq!(m.overhead(18), vec![]);
    assert_eq!(m.overhead(25), vec![(s(25), 1)]);
    assert_eq!(m.overhead(1), vec![(s(1), 1), (s(1) + 1, 1)]);
    // meta_bg from descriptor block 1 on: block 0 stays in the classic table (one block)
    let late = geometry(Some(1), None);
    assert_eq!(late.desc_block(0), 2);
    assert_eq!(late.desc_block(1), s(16));
    assert_eq!(late.overhead(3), vec![(s(3), 1), (s(3) + 1, 1)]);
}

#[test]
fn crc16_of_the_usual_check_text() {
    assert_eq!(crc16(0, b"123456789"), 0xBB3D);
    assert_eq!(crc16(crc16(!0, b"1234"), b"56789"), crc16(!0, b"123456789"));
}
