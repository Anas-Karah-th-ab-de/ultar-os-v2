//! Large files that are not simply their blocks in a row (OFFEN-PLAN 3.9): with holes, with blocks that
//! are allocated but not written (`fallocate`), or with blocks beyond their end. Such a file is read with
//! zeros where nothing was written, and a write into a hole gives it blocks there.
//!
//! Blocks that were never written are not kept: when the extent tree is written anew they are given back
//! (what they would have held reads as zero either way).

use crate::{push_run, Extent, Plan, Refused, Runs, HOLE};
use alloc::vec::Vec;

/// Adds `len` blocks without a place on the disk at the end of `runs`.
pub fn push_hole(runs: &mut Runs, len: u64) {
    match runs.last_mut() {
        Some(last) if last.0 == HOLE => last.1 += len,
        _ if len > 0 => runs.push((HOLE, len)),
        _ => {}
    }
}

/// Like [`crate::append_plan`] for any file made of extents: its holes and unwritten parts are runs from
/// [`HOLE`], and the blocks that hold nothing of the file (unwritten, or beyond its end) are named second.
///
/// When the size ends inside a hole, the last block is not part of the plan (`tail_block` is `None`
/// although `tail_bytes` is not 0): its bytes are zeros that are written like new ones.
pub fn sparse_plan(
    size: u64,
    block_size: u64,
    extents: &[Extent],
) -> Result<(Plan, Runs), Refused> {
    if block_size == 0 {
        return Err(Refused::Invalid);
    }
    let need = size.div_ceil(block_size);
    let mut sorted: Vec<Extent> = extents.to_vec();
    sorted.sort_unstable_by_key(|e| e.file_block);
    let (mut runs, mut spare) = (Runs::new(), Runs::new());
    // `next`: end of the last extent; `at`: blocks in `runs`
    let (mut next, mut at) = (0u64, 0u64);
    for e in &sorted {
        if e.blocks == 0 {
            return Err(Refused::Invalid);
        }
        if e.file_block < next {
            return Err(Refused::Beyond);
        }
        next = e.file_block.checked_add(e.blocks).ok_or(Refused::Invalid)?;
        let kept = if e.uninit { 0 } else { next.min(need).saturating_sub(e.file_block) };
        if kept > 0 {
            push_hole(&mut runs, e.file_block - at);
            push_run(&mut runs, e.disk_block, kept);
            at = e.file_block + kept;
        }
        if kept < e.blocks {
            spare.push((e.disk_block + kept, e.blocks - kept));
        }
    }
    push_hole(&mut runs, need - at);
    let tail_bytes = size % block_size;
    let mut blocks = need;
    let mut tail_block = None;
    match runs.last_mut() {
        Some(last) if tail_bytes != 0 && last.0 == HOLE => {
            last.1 -= 1;
            blocks -= 1;
        }
        Some(last) if tail_bytes != 0 => tail_block = Some(last.0 + last.1 - 1),
        _ => {}
    }
    runs.retain(|r| r.1 > 0);
    Ok((Plan { runs, blocks, tail_block, tail_bytes }, spare))
}

/// The runs that have blocks on the disk.
pub fn placed(runs: &[(u64, u64)]) -> Runs {
    runs.iter().copied().filter(|r| r.0 != HOLE).collect()
}

/// The runs that have blocks on the disk, each with its first block in the file:
/// `(file block, disk block, blocks)`.
pub fn located(runs: &[(u64, u64)]) -> Vec<(u64, u64, u64)> {
    let mut at = 0;
    let mut out = Vec::new();
    for &(start, len) in runs {
        if start != HOLE {
            out.push((at, start, len));
        }
        at += len;
    }
    out
}

/// Puts the blocks `new` in the place of the file blocks from `first` on (all of them in `runs`).
pub fn put_runs(runs: &mut Runs, first: u64, new: &[(u64, u64)]) {
    let end = first + new.iter().map(|r| r.1).sum::<u64>();
    let mut out = Runs::new();
    let mut add = |start: u64, len: u64| match start {
        HOLE => push_hole(&mut out, len),
        _ => push_run(&mut out, start, len),
    };
    let mut at = 0u64;
    let mut placed = false;
    for &(start, len) in runs.iter() {
        let stop = at + len;
        if at < first {
            add(start, len.min(first - at));
        }
        if !placed && stop > first {
            new.iter().for_each(|&(s, l)| add(s, l));
            placed = true;
        }
        if stop > end {
            let skip = end.saturating_sub(at);
            add(if start == HOLE { HOLE } else { start + skip }, len - skip);
        }
        at = stop;
    }
    *runs = out;
}
