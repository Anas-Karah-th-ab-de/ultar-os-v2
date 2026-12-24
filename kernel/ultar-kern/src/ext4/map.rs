//! Where the blocks of an inode lie, whichever way it says so: by extents (`tree.rs`), or by block numbers as on
//! ext2 and ext3 (`ultar_ext4::blockmap`, OFFEN-PLAN 3.9). Reading takes both; written anew a file gets
//! extents where the file system has them, else numbers – an inode with extents on a file system without that
//! feature is damage to e2fsck, which clears the file (before 24.12.2026 every file written to an ext3 stick).

use super::{crc32c, extent_entries, extent_node_ok, le16, le32, now_secs, put16, put32, Ext4, Inode, WResult, EXTENT_NODES_MAX, IS_DIR, READ_FAILED};
use super::journal::WRITE_FAILED;
use crate::msg::{EXT4_NOT_FILE, EXT4_TOO_BIG};
use alloc::vec::Vec;
use ultar_ext4::blockmap::{self, Map};
use ultar_ext4::sparse::placed;
use ultar_ext4::{Extent, Runs};

/// `i_flags`: the inode has extents; an indexed directory; its bytes are in the inode itself.
pub(super) const EXTENTS: u64 = 0x80000;
const INDEX: u64 = 0x1000;
pub(super) const INLINE: u64 = 0x1000_0000;
/// Encrypted, or sealed with hashes (`verity`): bytes written as they are would be damage.
pub(super) const SEALED: u64 = 0x800 | 0x10_0000;
/// The start of a block of attributes, and the size from which on a superblock says that it has such a file.
const ATTR_MAGIC: u64 = 0xEA02_0000;
const LARGE: u64 = 1 << 31;
/// `i_blocks` counts file system blocks, not sectors (a file over 2 TiB); it has blocks behind its end. Neither
/// is so once the map is written anew.
const COUNTED: u64 = 0x4_0000 | 0x40_0000;

impl Ext4 {
    /// The blocks of the regular file, directory or long link `node` that lie inside its size, in order (of extents
    /// also those behind it). `None`: a part of its map could not be read.
    pub(super) fn mapped(&self, node: &Inode) -> Option<Vec<Extent>> {
        self.mapped_to(node, node.size.div_ceil(self.bs))
    }

    /// The first `blocks` blocks of `node` ([`Ext4::mapped`]).
    pub(super) fn mapped_to(&self, node: &Inode, blocks: u64) -> Option<Vec<Extent>> {
        if u64::from(node.flags) & EXTENTS != 0 {
            return self.extents(&node.block);
        }
        Some(blockmap::read(&node.block, self.bs, (blocks, self.blocks), &mut |b| self.meta_blocks(b, 1))?.0)
    }

    /// The inode `ino` whose content is to be replaced: a file – not a directory, and not a link, a device or
    /// a pipe either (what stands there is no content; before 24.12.2026 it was overwritten).
    pub(super) fn may_replace(&self, ino: u64) -> WResult<u64> {
        match self.inode(ino).ok_or(READ_FAILED)?.mode & 0xF000 {
            0x8000 => Ok(ino),
            0x4000 => Err(IS_DIR),
            _ => Err(EXT4_NOT_FILE),
        }
    }

    /// All blocks an inode has, to give them back: its content and the blocks that lead there.
    pub(super) fn inode_blocks(&self, raw: &[u8]) -> Runs {
        let flags = le32(raw, 32);
        // the target of a fast link is no list of block numbers and must never be freed as such. Nor are the
        // numbers of a device there, and pipes and sockets have none
        let kind = le16(raw, 0) & 0xF000;
        if flags & INLINE != 0 || self.is_fast(raw) || !matches!(kind, 0x8000 | 0x4000 | 0xA000) {
            return Runs::new();
        }
        if flags & EXTENTS == 0 {
            return self.numbered(raw).map(|(data, mut tree)| {
                tree.extend(data);
                tree
            })
            .unwrap_or_default();
        }
        fn walk(fs: &Ext4, node: &[u8], out: &mut Runs, d: u64, budget: &mut u32) {
            if !extent_node_ok(node, d) {
                return;
            }
            for e in extent_entries(node) {
                if d == 0 {
                    let len = le16(e, 4);
                    out.push((le32(e, 8) | le16(e, 6) << 32, if len > 32768 { len - 32768 } else { len }));
                } else {
                    let leaf = le32(e, 4) | le16(e, 8) << 32;
                    let Some(left) = budget.checked_sub(1) else { return };
                    *budget = left;
                    out.push((leaf, 1));
                    if let Some(b) = fs.read_blocks(leaf, 1) {
                        walk(fs, &b, out, d - 1, budget);
                    }
                }
            }
        }
        let (mut out, mut budget) = (Runs::new(), EXTENT_NODES_MAX);
        walk(self, &raw[40..100], &mut out, le16(raw, 46), &mut budget);
        out
    }

    /// Data runs (in file order) and the blocks that lead to them (an extent tree or blocks of numbers).
    pub(super) fn data_and_tree(&self, raw: &[u8]) -> Option<(Runs, Runs)> {
        if le32(raw, 32) & EXTENTS == 0 {
            return self.numbered(raw);
        }
        fn walk(fs: &Ext4, node: &[u8], (data, tree): (&mut Runs, &mut Runs), d: u64, budget: &mut u32) -> Option<()> {
            if !extent_node_ok(node, d) {
                return None;
            }
            for k in 0..le16(node, 2) as usize {
                let e = node.get(12 + k * 12..24 + k * 12)?;
                if d == 0 {
                    let len = le16(e, 4);
                    data.push((le32(e, 8) | le16(e, 6) << 32, if len > 32768 { len - 32768 } else { len }));
                } else {
                    let leaf = le32(e, 4) | le16(e, 8) << 32;
                    *budget = budget.checked_sub(1)?;
                    tree.push((leaf, 1));
                    walk(fs, &fs.read_blocks(leaf, 1)?, (data, tree), d - 1, budget)?;
                }
            }
            Some(())
        }
        let (mut data, mut tree, mut budget) = (Runs::new(), Runs::new(), EXTENT_NODES_MAX);
        walk(self, &raw[40..100], (&mut data, &mut tree), le16(raw, 46), &mut budget)?;
        Some((data, tree))
    }

    /// [`Ext4::data_and_tree`] of an inode with block numbers: all of them, also behind its end.
    fn numbered(&self, raw: &[u8]) -> Option<(Runs, Runs)> {
        let (data, tree) = blockmap::read(&raw[40..100], self.bs, (u64::MAX, self.blocks), &mut |b| self.read_blocks(b, 1))?;
        Some((data.iter().map(|e| (e.disk_block, e.blocks)).collect(), tree))
    }

    /// Whether the inode `raw` is a link whose target stands where others have their map: `i_blocks` counts nothing
    /// but the block of its attributes (this is how Linux tells them apart).
    pub(super) fn is_fast(&self, raw: &[u8]) -> bool {
        le16(raw, 0) & 0xF000 == 0xA000 && le32(raw, 32) & (EXTENTS | INLINE) == 0 && le32(raw, 0x1C) <= self.attr_sectors(raw)
    }

    /// 512-byte sectors of the block that holds an inode's attributes (`i_file_acl`): counted in `i_blocks`.
    fn attr_sectors(&self, raw: &[u8]) -> u64 {
        if le32(raw, 0x68) | le16(raw, 0x76) << 32 != 0 { self.bs / 512 } else { 0 }
    }

    /// The block that holds the attributes of the inode `raw`, which goes: to be given back – unless other inodes
    /// share it, then it only counts one less. (Before 24.12.2026 it stayed taken without an owner.)
    pub(super) fn drop_attrs(&self, raw: &mut [u8]) -> WResult<Runs> {
        let b = le32(raw, 0x68) | le16(raw, 0x76) << 32;
        put32(raw, 0x68, 0);
        put16(raw, 0x76, 0);
        if b == 0 {
            return Ok(Runs::new());
        }
        let mut blk = self.block(b)?;
        match le32(&blk, 4) {
            // damage: nobody's to give away
            _ if le32(&blk, 0) != ATTR_MAGIC => return Ok(Runs::new()),
            0 | 1 => return Ok(alloc::vec![(b, 1)]),
            more => put32(&mut blk, 4, more - 1),
        }
        let sb = self.sb().ok_or(READ_FAILED)?;
        if self.csum(&sb) {
            put32(&mut blk, 16, 0);
            let c = crc32c(crc32c(self.seed(&sb), &b.to_le_bytes()), &blk);
            put32(&mut blk, 16, u64::from(c));
        }
        self.put_block(b, &blk)?;
        Ok(Runs::new())
    }

    /// Whether the file system can hold a file of `len` bytes in `sectors`; one over 2 GiB is noted in the
    /// superblock (`large_file`: e2fsck misses it otherwise).
    fn note_size(&self, len: u64, sectors: u64) -> WResult<()> {
        if len < LARGE && sectors <= u64::from(u32::MAX) {
            return Ok(());
        }
        let mut sb = self.sb().ok_or(READ_FAILED)?;
        let known = le32(&sb, 100);
        // a file system of revision 0 has no features; the count of sectors has 32 bits without `huge_file`
        if le32(&sb, 76) == 0 || (sectors > u64::from(u32::MAX) && known & 0x8 == 0) {
            return Err(EXT4_TOO_BIG);
        }
        if len >= LARGE && known & 0x2 == 0 {
            put32(&mut sb, 100, known | 0x2);
            self.write_sb(&mut sb).ok_or(WRITE_FAILED)?;
        }
        Ok(())
    }

    /// The map over `runs` (the content, `len` bytes, in order; holes among them have no place), size, block
    /// count and times into the raw inode; the blocks the map itself takes. They are written, the inode is not.
    pub(super) fn put_inode_runs(&self, ino: u64, raw: &mut [u8], runs: &[(u64, u64)], len: u64) -> WResult<Runs> {
        let (root, tree) = if self.form.extents { self.extent_tree(ino, raw, runs)? } else { self.number_blocks(runs)? };
        let blocks = placed(runs).iter().chain(&tree).map(|r| r.1).sum::<u64>();
        let sectors = blocks * self.bs / 512 + self.attr_sectors(raw);
        if let Err(e) = self.note_size(len, sectors) {
            let _ = self.free_new(&tree);
            return Err(e);
        }
        raw[40..100].copy_from_slice(&root);
        // the index flag of a directory stays: it keeps its index blocks byte for byte (3.15)
        let dir = le16(raw, 0) & 0xF000 == 0x4000;
        let flags = le32(raw, 32) & !(EXTENTS | COUNTED | if dir { 0 } else { INDEX }) | if self.form.extents { EXTENTS } else { 0 };
        put32(raw, 32, flags);
        put32(raw, 4, len);
        put32(raw, 108, len >> 32);
        put32(raw, 0x1C, sectors);
        put16(raw, 0x74, sectors >> 32);
        let now = now_secs();
        put32(raw, 0x0C, now);
        put32(raw, 0x10, now);
        Ok(tree)
    }

    /// The 60 bytes of an inode without extents for `runs`, and the blocks of numbers it needs, written.
    fn number_blocks(&self, runs: &[(u64, u64)]) -> WResult<([u8; 60], Runs)> {
        let map = Map::new(runs, self.bs).ok_or(EXT4_TOO_BIG)?;
        let need = map.blocks();
        let taken = if need > 0 { self.alloc_blocks(need)? } else { Runs::new() };
        let mut free = taken.iter().flat_map(|&(s, l)| s..s + l);
        let root = map.write(&mut || free.next().filter(|b| *b < 1 << 32), &mut |b, data| self.put_data(b, data).ok());
        match root {
            Some(root) => Ok((root, taken)),
            None => {
                let _ = self.free_new(&taken);
                Err(READ_FAILED)
            }
        }
    }
}
