//! # ultar-ext4 - the block runs of a large ext4 file
//!
//! **Area:** drivers, kernel part. The kernel keeps a file in memory while it is open; a file
//! beyond what memory holds is read from and written to its disk piece by piece instead
//! (`kernel/ultar-kern/src/ext4/spool.rs`, `ofile/large.rs`). This crate holds the arithmetic of
//! that, so it can be tested on the host:
//!
//! * [`append_plan`]: whether an existing file can grow at its end without its blocks being
//!   copied, and where its last, partly filled block lies;
//! * [`push_run`]: new blocks join the runs of the file (one extent holds [`EXTENT_MAX`] blocks);
//! * [`map_blocks`], [`span`]: the disk blocks behind a range of bytes;
//! * [`new_runs`]: the blocks that were added, to give them back when the file is not finished;
//! * [`blockmap`]: files without extents (ext2, ext3): their block numbers read and written;
//! * [`cache::BlockCache`]: the bounded cache of metadata blocks (inodes, directories) and how a
//!   write drops what it touched;
//! * [`dirent`]: where a new entry fits in a directory block and where a name lies, without an
//!   index past a block that comes broken from the disk;
//! * [`htree`]: the name hash and the index blocks of indexed (HTree) directories;
//! * [`inline`]: files and folders whose bytes lie in their inode;
//! * [`journal`]: the journal's layout (JBD2): writing a transaction, replaying after a power cut;
//! * [`sparse`]: files with holes, blocks allocated but not written, or blocks beyond their end;
//! * [`extent_levels`]: how deep an extent tree over a number of extents must be.
//!
//! A *run* is `(first disk block, number of blocks)`; the runs of a file are kept in file order
//! without gaps, so the position of a run in the file is the sum of the runs before it. A part without
//! blocks is a run that starts at [`HOLE`].
//!
//! Everything is `no_std` with `alloc`, without `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

use alloc::vec::Vec;

/// Runs of a file: `(first disk block, number of blocks)`, in file order.
pub type Runs = Vec<(u64, u64)>;

pub mod blockmap;
#[cfg(test)]
mod blockmap_tests;
pub mod cache;
#[cfg(test)]
mod cache_tests;
pub mod dirent;
#[cfg(test)]
mod dirent_tests;
pub mod htree;
#[cfg(test)]
mod htree_tests;
pub mod inline;
#[cfg(test)]
mod inline_tests;
pub mod journal;
#[cfg(test)]
mod journal_tests;
pub mod sparse;
#[cfg(test)]
mod sparse_tests;
#[cfg(test)]
mod tests;

/// Most blocks of one initialised extent.
pub const EXTENT_MAX: u64 = 32768;

/// "First disk block" of a run without blocks: beyond every disk (ext4 has 48-bit block numbers).
pub const HOLE: u64 = u64::MAX;

/// Block `skip` of a run from `start` on (a hole has none).
const fn inside(start: u64, skip: u64) -> u64 {
    if start == HOLE { HOLE } else { start + skip }
}

/// One leaf entry of an extent tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// First block in the file.
    pub file_block: u64,
    /// First block on the disk.
    pub disk_block: u64,
    /// Number of blocks.
    pub blocks: u64,
    /// Allocated but not written (reads as zero).
    pub uninit: bool,
}

/// Why a file cannot grow at its end piece by piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A part of the file has no blocks (a sparse file).
    Hole,
    /// A part of the file is allocated but not written.
    Uninit,
    /// The file owns blocks beyond its size (or two extents cover the same block).
    Beyond,
    /// The block size is zero or an extent is empty: not a valid file.
    Invalid,
}

/// An existing file that can grow at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The runs of the file in file order.
    pub runs: Vec<(u64, u64)>,
    /// Blocks of the file (all of them stay where they are).
    pub blocks: u64,
    /// The disk block of the last block when the size does not end on a block boundary: new
    /// bytes fill it up in place (they lie beyond the size until the inode is written).
    pub tail_block: Option<u64>,
    /// Bytes of the file in that block.
    pub tail_bytes: u64,
}

/// Checks that the file of `size` bytes with the leaf entries `extents` covers exactly its
/// blocks, all written, and gives its runs.
pub fn append_plan(size: u64, block_size: u64, extents: &[Extent]) -> Result<Plan, Refused> {
    if block_size == 0 {
        return Err(Refused::Invalid);
    }
    let need = size.div_ceil(block_size);
    let mut sorted: Vec<Extent> = extents.to_vec();
    sorted.sort_unstable_by_key(|e| e.file_block);
    let mut runs = Vec::new();
    let mut next = 0u64;
    for e in &sorted {
        if e.blocks == 0 {
            return Err(Refused::Invalid);
        }
        if e.file_block > next {
            return Err(Refused::Hole);
        }
        if e.file_block < next || e.file_block + e.blocks > need {
            return Err(Refused::Beyond);
        }
        if e.uninit {
            return Err(Refused::Uninit);
        }
        push_run(&mut runs, e.disk_block, e.blocks);
        next += e.blocks;
    }
    if next < need {
        return Err(Refused::Hole);
    }
    let tail_bytes = size % block_size;
    let last = runs.last().map(|&(start, len)| start + len - 1);
    Ok(Plan { runs, blocks: need, tail_block: last.filter(|_| tail_bytes != 0), tail_bytes })
}

/// Adds `len` blocks from disk block `start` at the end of `runs`: they extend the last run
/// when they follow it on the disk, and no run grows beyond [`EXTENT_MAX`].
pub fn push_run(runs: &mut Vec<(u64, u64)>, mut start: u64, mut len: u64) {
    if let Some(last) = runs.last_mut() {
        if last.0 != HOLE && last.0 + last.1 == start && last.1 < EXTENT_MAX {
            let take = len.min(EXTENT_MAX - last.1);
            last.1 += take;
            start += take;
            len -= take;
        }
    }
    while len > 0 {
        let take = len.min(EXTENT_MAX);
        runs.push((start, take));
        start += take;
        len -= take;
    }
}

/// CRC-16 (polynomial 0x8005, reflected) of the group descriptors of a file system with `uninit_bg` but
/// without `metadata_csum`.
pub fn crc16(crc: u16, data: &[u8]) -> u16 {
    data.iter().fold(crc, |crc, &b| {
        (0..8).fold(crc ^ u16::from(b), |c, _| if c & 1 != 0 { c >> 1 ^ 0xA001 } else { c >> 1 })
    })
}

/// The disk pieces `(first disk block, blocks)` behind the file blocks `first .. first + count`,
/// in file order (holes start at [`HOLE`]). `None`: the runs do not hold all of them.
pub fn map_blocks(runs: &[(u64, u64)], first: u64, count: u64) -> Option<Vec<(u64, u64)>> {
    let end = first.checked_add(count)?;
    let mut out = Vec::new();
    let mut at = 0u64;
    let mut want = first;
    for &(start, len) in runs {
        if want >= end {
            break;
        }
        if want < at + len {
            let skip = want - at;
            let take = (len - skip).min(end - want);
            out.push((inside(start, skip), take));
            want += take;
        }
        at += len;
    }
    (want == end).then_some(out)
}

/// The blocks that hold `len` bytes from byte `pos` on: (first file block, number of blocks,
/// bytes to skip in the first block). `None`: no bytes, no block size, or beyond what counts.
pub fn span(pos: u64, len: u64, block_size: u64) -> Option<(u64, u64, u64)> {
    if len == 0 || block_size == 0 {
        return None;
    }
    let end = pos.checked_add(len)?;
    let first = pos / block_size;
    Some((first, end.div_ceil(block_size) - first, pos % block_size))
}

/// The runs after the first `kept` blocks: what was added to a file that had `kept` blocks.
pub fn new_runs(runs: &[(u64, u64)], kept: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut at = 0u64;
    for &(start, len) in runs {
        if at >= kept {
            out.push((start, len));
        } else if at + len > kept {
            let skip = kept - at;
            out.push((inside(start, skip), len - skip));
        }
        at += len;
    }
    out
}

/// The shape of an extent tree over `entries` leaf entries (OFFEN-PLAN 3.14): the number of tree
/// blocks on each level, leaves first; empty when the entries fit in the inode itself
/// (`in_inode`, 4 in ext4). `per_block` entries fit in one tree block. Every level above holds an
/// index entry per block of the level below, until the top level fits in the inode – as deep as it
/// takes, up to `max_depth` levels (Linux: 5) and `max_nodes` blocks in all (what the reader walks
/// at most); `None` beyond either, and for `per_block` < 2 or `in_inode` 0.
pub fn extent_levels(
    entries: usize,
    per_block: usize,
    in_inode: usize,
    max_depth: usize,
    max_nodes: usize,
) -> Option<Vec<usize>> {
    if per_block < 2 || in_inode == 0 {
        return None;
    }
    let mut levels = Vec::new();
    let mut n = entries;
    while n > in_inode {
        n = n.div_ceil(per_block);
        levels.push(n);
        if levels.len() > max_depth {
            return None;
        }
    }
    (levels.iter().sum::<usize>() <= max_nodes).then_some(levels)
}

/// Where the superblock backups and the group descriptor blocks of an ext4 lie (OFFEN-PLAN 3.14:
/// `meta_bg`, `sparse_super2`), as Linux (`descriptor_loc`, `ext4_bg_has_super`) and e2fsprogs
/// (`ext2fs_super_and_bgd_loc2`) find them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    /// Block size in bytes.
    pub block_size: u64,
    /// The first data block (1 with 1-KiB blocks, else 0).
    pub first_data: u64,
    /// Blocks per group.
    pub blocks_per_group: u64,
    /// Group descriptors per block.
    pub desc_per_block: u64,
    /// Blocks of the group descriptor table (all groups).
    pub desc_blocks: u64,
    /// Blocks reserved after the table for growing it (`s_reserved_gdt_blocks`).
    pub reserved_gdt: u64,
    /// `sparse_super`: backups only in groups 0, 1 and powers of 3, 5 and 7.
    pub sparse_super: bool,
    /// `sparse_super2`: backups only in group 0 and these two groups (0: none).
    pub backups: Option<[u64; 2]>,
    /// `meta_bg`: `s_first_meta_bg` (descriptor blocks from that one on lie in their meta group).
    pub first_meta_bg: Option<u64>,
}

impl Geometry {
    /// Whether group `g` holds a superblock (the primary or a backup).
    pub fn has_super(&self, g: u64) -> bool {
        if g == 0 {
            return true;
        }
        if let Some(b) = self.backups {
            return g == b[0] || g == b[1];
        }
        if !self.sparse_super || g <= 1 {
            return true;
        }
        [3u64, 5, 7].iter().any(|&b| {
            let mut p = b;
            while p < g {
                p = p.saturating_mul(b);
            }
            p == g
        })
    }

    /// The first block of group `g`.
    pub fn group_start(&self, g: u64) -> u64 {
        g.saturating_mul(self.blocks_per_group).saturating_add(self.first_data)
    }

    /// The disk block of group descriptor block `nr` (the primary copy).
    pub fn desc_block(&self, nr: u64) -> u64 {
        match self.first_meta_bg {
            Some(first) if nr >= first => {
                let bg = self.desc_per_block.saturating_mul(nr);
                let mut skip = u64::from(self.has_super(bg));
                if self.block_size == 1024 && nr == 0 && self.first_data == 0 {
                    skip += 1;
                }
                self.group_start(bg).saturating_add(skip)
            }
            _ => self.first_data + 1 + nr,
        }
    }

    /// The blocks of group `g` that hold a superblock or descriptors (with the reserved ones):
    /// `(first block, count)` runs.
    pub fn overhead(&self, g: u64) -> Vec<(u64, u64)> {
        let start = self.group_start(g);
        let sup = self.has_super(g);
        let mut out = Vec::new();
        if sup {
            out.push((start, 1));
        }
        match self.first_meta_bg {
            Some(first) if g / self.desc_per_block.max(1) >= first => {
                let r = g % self.desc_per_block.max(1);
                if r == 0 || r == 1 || r == self.desc_per_block.max(1) - 1 {
                    out.push((start + u64::from(sup), 1));
                }
            }
            Some(first) if sup => out.push((start + 1, first)),
            None if sup => out.push((start + 1, self.desc_blocks + self.reserved_gdt)),
            _ => {}
        }
        out
    }
}
