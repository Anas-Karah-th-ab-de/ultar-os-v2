//! The extent tree of a file written anew: the 60 bytes in its inode and the blocks below them.

use super::{crc32c, put16, put32, Ext4, WResult, EXTENT_DEPTH_MAX, EXTENT_NODES_MAX, NO_SPACE};
use alloc::vec::Vec;
use ultar_ext4::{sparse, Runs};

/// A run of blocks: first block in the file, first block on the disk, blocks.
type Placed = (u64, u64, u64);

impl Ext4 {
    /// Writes a leaf node: header (magic, entries, `max`) and the entries `runs`, each with its first
    /// logical block.
    fn leaf_node(node: &mut [u8], runs: &[Placed], max: usize) {
        put16(node, 0, 0xF30A);
        put16(node, 2, runs.len() as u64);
        put16(node, 4, max as u64);
        put16(node, 6, 0);
        for (k, &(logical, start, len)) in runs.iter().enumerate() {
            let (start, len) = sparse::entry(start, len);
            let o = 12 + k * 12;
            put32(node, o, logical);
            put16(node, o + 4, len);
            put16(node, o + 6, start >> 32);
            put32(node, o + 8, start);
        }
    }

    /// Writes an index node: header (magic, entries, `max`, `depth`) and the entries
    /// `(child block, first logical block below it)`.
    fn index_node(node: &mut [u8], entries: &[(u64, u64)], max: usize, depth: u64) {
        put16(node, 0, 0xF30A);
        put16(node, 2, entries.len() as u64);
        put16(node, 4, max as u64);
        put16(node, 6, depth);
        for (k, &(child, first)) in entries.iter().enumerate() {
            let o = 12 + k * 12;
            put32(node, o, first);
            put32(node, o + 4, child);
            put16(node, o + 8, child >> 32);
        }
    }

    /// One block of an extent tree, written by `node` (it gets the most entries), with its checksum tail.
    fn tree_block(&self, sb: &[u8], ino: u64, raw: &[u8], node: impl FnOnce(&mut [u8], usize)) -> Vec<u8> {
        let per = self.leaf_capacity();
        let mut blk = alloc::vec![0u8; self.bs as usize];
        node(&mut blk, per);
        let tail = 12 + 12 * per;
        if self.csum(sb) {
            let c = crc32c(self.inode_seed(sb, ino, raw), &blk[..tail]);
            put32(&mut blk, tail, c as u64);
        }
        blk
    }

    /// The 60-byte extent root of the inode for `runs`, and the tree blocks it needs. Up to 4
    /// runs fit in the inode itself (depth 0); more get leaves of `leaf_capacity` runs, and above
    /// them as many levels of index blocks as it takes until the top level fits in the inode
    /// (`ultar_ext4::extent_levels`, OFFEN-PLAN 3.14) – up to Linux's depth 5 and as many tree blocks
    /// as the reader walks ([`EXTENT_NODES_MAX`]: a tree it could not read back again is refused).
    /// Depth 1 alone ended at about 170 GiB (the 193-GiB file of the device report HW-8d7b36cb I3),
    /// depth 2 at 4 index blocks (1 KiB blocks: 28 224 extents). The tree blocks are written (with
    /// checksum) before returning.
    /// Holes among the runs have no entry.
    pub(super) fn extent_tree(&self, ino: u64, raw: &[u8], runs: &[(u64, u64)]) -> WResult<([u8; 60], Runs)> {
        let runs = sparse::located(runs);
        let mut root = [0u8; 60];
        let per = self.leaf_capacity();
        let levels = ultar_ext4::extent_levels(runs.len(), per, 4, EXTENT_DEPTH_MAX as usize, EXTENT_NODES_MAX as usize).ok_or(crate::msg::EXT4_FRAGMENTED)?;
        if levels.is_empty() {
            Self::leaf_node(&mut root, &runs, 4);
            return Ok((root, Vec::new()));
        }
        let sb = self.sb().ok_or("Lesefehler")?;
        let total: usize = levels.iter().sum();
        let blocks: Vec<u64> = self.alloc_blocks(total as u64)?.iter().flat_map(|&(s, l)| s..s + l).collect();
        let taken: Vec<(u64, u64)> = blocks.iter().map(|&b| (b, 1)).collect();
        let mut free = blocks.iter().copied();
        // (block, first logical block) of each node of the level being written, leaves first
        let mut level = Vec::new();
        for chunk in runs.chunks(per) {
            let leaf = free.next().ok_or(NO_SPACE)?;
            level.push((leaf, chunk[0].0));
            let blk = self.tree_block(&sb, ino, raw, |node, max| Self::leaf_node(node, chunk, max));
            if let Err(e) = self.put_new(leaf, &blk) {
                let _ = self.free_new(&taken);
                return Err(e);
            }
        }
        for depth in 1..levels.len() as u64 {
            let mut upper = Vec::new();
            for chunk in level.chunks(per) {
                let node = free.next().ok_or(NO_SPACE)?;
                upper.push((node, chunk[0].1));
                let blk = self.tree_block(&sb, ino, raw, |n, max| Self::index_node(n, chunk, max, depth));
                if let Err(e) = self.put_new(node, &blk) {
                    let _ = self.free_new(&taken);
                    return Err(e);
                }
            }
            level = upper;
        }
        Self::index_node(&mut root, &level, 4, levels.len() as u64);
        Ok((root, taken))
    }
}
