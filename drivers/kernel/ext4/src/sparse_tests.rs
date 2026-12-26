//! Host tests: files with holes, unwritten parts and blocks beyond their end.

use crate::sparse::*;
use crate::*;

fn ext(file_block: u64, disk_block: u64, blocks: u64) -> Extent {
    Extent { file_block, disk_block, blocks, uninit: false }
}

#[test]
fn a_file_without_holes_has_the_same_plan() {
    let e = [ext(0, 100, 2), ext(2, 500, 1)];
    let (plan, spare) = sparse_plan(2 * 4096 + 5, 4096, &e).expect("plan");
    assert_eq!(Ok(plan), append_plan(2 * 4096 + 5, 4096, &e));
    assert!(spare.is_empty());
}

#[test]
fn holes_are_runs_without_a_place() {
    // a hole at the start, in the middle and at the end
    let (plan, spare) = sparse_plan(10 * 4096, 4096, &[ext(1, 100, 2), ext(5, 7, 1)]).expect("plan");
    assert_eq!(plan.runs, vec![(HOLE, 1), (100, 2), (HOLE, 2), (7, 1), (HOLE, 4)]);
    assert_eq!((plan.blocks, plan.tail_block), (10, None));
    assert!(spare.is_empty());
    assert_eq!(placed(&plan.runs), vec![(100, 2), (7, 1)]);
    assert_eq!(located(&plan.runs), vec![(1, 100, 2), (5, 7, 1)]);
    // block 5 on the disk behind a hole of five blocks is not its continuation
    let (plan, _) = sparse_plan(6 * 4096, 4096, &[ext(5, 5, 1)]).expect("plan");
    assert_eq!(plan.runs, vec![(HOLE, 5), (5, 1)]);
    // nothing but a hole
    let (plan, _) = sparse_plan(3 * 4096, 4096, &[]).expect("plan");
    assert_eq!(plan.runs, vec![(HOLE, 3)]);
}

#[test]
fn a_size_that_ends_in_a_hole_leaves_its_last_block_out() {
    let (plan, _) = sparse_plan(3 * 4096 + 9, 4096, &[ext(0, 50, 1)]).expect("plan");
    assert_eq!((plan.runs, plan.blocks), (vec![(50, 1), (HOLE, 2)], 3));
    assert_eq!((plan.tail_block, plan.tail_bytes), (None, 9));
    let (plan, _) = sparse_plan(4096 + 9, 4096, &[ext(0, 50, 1)]).expect("plan");
    assert_eq!((plan.runs, plan.blocks), (vec![(50, 1)], 1));
}

#[test]
fn blocks_without_content_are_named() {
    let unwritten = Extent { file_block: 1, disk_block: 200, blocks: 2, uninit: true };
    // written, allocated, written across the end, beyond the end
    let e = [ext(0, 10, 1), unwritten, ext(3, 300, 4), ext(9, 400, 2)];
    let (plan, spare) = sparse_plan(5 * 4096 - 1, 4096, &e).expect("plan");
    assert_eq!(plan.runs, vec![(10, 1), (HOLE, 2), (300, 2)]);
    assert_eq!((plan.tail_block, plan.tail_bytes), (Some(301), 4095));
    assert_eq!(spare, vec![(200, 2), (302, 2), (400, 2)]);
}

#[test]
fn blocks_that_were_never_written_have_a_place_and_read_as_zeros() {
    // five written blocks, more unwritten ones than one extent holds, then two written ones
    let mut runs = vec![(100, 5)];
    push_run(&mut runs, 105 | UNWRITTEN, EXTENT_MAX + 7);
    push_run(&mut runs, 40_000, 2);
    assert_eq!(runs, vec![(100, 5), (105 | UNWRITTEN, EXTENT_MAX), (32_873 | UNWRITTEN, 7), (40_000, 2)]);
    assert!(is_empty(HOLE) && is_empty(runs[1].0) && !is_empty(runs[0].0) && !is_empty(runs[3].0));
    assert_eq!(placed(&runs), vec![(100, 5), (105, EXTENT_MAX), (32_873, 7), (40_000, 2)]);
    // an extent says by its length that nothing was written: 32768 and one more at least, 65535 at most
    let entries: Vec<_> = located(&runs).iter().map(|&(at, start, len)| (at, entry(start, len))).collect();
    let last = 5 + EXTENT_MAX;
    assert_eq!(
        entries,
        vec![(0, (100, 5)), (5, (105, 65_535)), (last - 1, (32_872, 32_769)), (last, (32_873, 32_775)), (last + 7, (40_000, 2))]
    );
    // written in the middle: only those blocks are, their neighbours keep their place (and join again)
    put_runs(&mut runs, 10, &[(110, 3)]);
    assert_eq!(runs, vec![(100, 5), (105 | UNWRITTEN, 5), (110, 3), (113 | UNWRITTEN, EXTENT_MAX - 1), (40_000, 2)]);
    // and what is read back from the disk is the same file
    let back: Vec<Extent> = located(&runs)
        .iter()
        .map(|&(file_block, start, blocks)| Extent { file_block, disk_block: start & !UNWRITTEN, blocks, uninit: is_empty(start) })
        .collect();
    let blocks = runs.iter().map(|r| r.1).sum::<u64>();
    let (plan, spare) = sparse_plan(blocks * 4096, 4096, &back).expect("plan");
    assert_eq!(plan.runs[..3], [(100, 5), (HOLE, 5), (110, 3)]);
    assert_eq!(spare.iter().map(|r| r.1).sum::<u64>(), EXTENT_MAX + 7 - 3);
}

#[test]
fn what_no_file_looks_like_is_refused() {
    assert_eq!(sparse_plan(9 * 4096, 4096, &[ext(0, 10, 2), ext(1, 30, 2)]), Err(Refused::Beyond));
    assert_eq!(sparse_plan(4096, 0, &[ext(0, 10, 1)]), Err(Refused::Invalid));
    assert_eq!(sparse_plan(4096, 4096, &[ext(0, 10, 0)]), Err(Refused::Invalid));
    assert_eq!(sparse_plan(4096, 4096, &[ext(u64::MAX, 5, 1)]), Err(Refused::Invalid));
}

#[test]
fn ranges_across_holes() {
    let runs = vec![(100, 2), (HOLE, 5), (7, 3)];
    assert_eq!(map_blocks(&runs, 1, 8), Some(vec![(101, 1), (HOLE, 5), (7, 2)]));
    assert_eq!(map_blocks(&runs, 3, 2), Some(vec![(HOLE, 2)]));
    assert_eq!(new_runs(&runs, 4), vec![(HOLE, 3), (7, 3)]);
}

#[test]
fn new_blocks_go_into_a_hole() {
    // every place and length, against a file block by block
    let runs = vec![(100, 2), (HOLE, 5), (7, 3), (HOLE, 1)];
    let flat = |r: &[(u64, u64)]| r.iter().flat_map(|&(s, l)| (0..l).map(move |k| if s == HOLE { 0 } else { s + k })).collect::<Vec<_>>();
    for first in 0..11u64 {
        for len in 1..=11 - first {
            let new = [(900, len.div_ceil(2)), (950, len / 2)];
            let mut got = runs.clone();
            put_runs(&mut got, first, &new);
            let mut want = flat(&runs);
            want.splice(first as usize..(first + len) as usize, flat(&new));
            assert_eq!(flat(&got), want, "{first} {len}");
            assert!(got.iter().all(|r| r.1 > 0));
        }
    }
    // neighbours on the disk join
    let mut runs = vec![(100, 2), (HOLE, 2)];
    put_runs(&mut runs, 2, &[(102, 1)]);
    assert_eq!(runs, vec![(100, 3), (HOLE, 1)]);
}
