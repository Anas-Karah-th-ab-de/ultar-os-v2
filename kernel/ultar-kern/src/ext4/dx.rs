//! New names in indexed (HTree) directories (docs/OFFEN-PLAN.md 3.15).
//!
//! The hash of the name picks the leaf through the index, as Linux does (`legacy`, `half_md4` or
//! `tea` with the file system's seed, signed or unsigned). A leaf with room takes the entry in
//! place. A full leaf is split at a hash boundary near half its bytes: the upper part goes to a new
//! block at the end of the directory, the index block above gets an entry for it; a full index
//! block below the root is halved, a full root gets a level below it – up to the two levels of a
//! directory without `largedir`. All of that goes into one new copy of the directory
//! ([`Ext4::set_data`]: blocks first, then the inode, then the old blocks are freed). Where none of
//! this works (levels full, an unknown hash kind, case folding, a broken index), the directory
//! loses its index ([`Ext4::unindex`]): Linux and e2fsck read it linearly, `e2fsck -D` indexes it
//! again. The block arithmetic is `ultar_ext4::htree`, tested on the host.

use super::{crc32c, le16, le32, put16, put32, Ext4, Inode, WResult, READ_FAILED};
use alloc::vec::Vec;
use ultar_ext4::{dirent, htree};

/// How an indexed directory hashes names.
struct Hasher {
    version: u8,
    unsigned: bool,
    seed: [u32; 4],
}

impl Hasher {
    fn hash(&self, name: &[u8]) -> Option<u32> {
        htree::name_hash(self.version, self.unsigned, self.seed, name)
    }
}

/// The directory being changed: superblock, inode number and raw inode (for the checksums), the
/// inode, the disk blocks of its logical blocks.
struct Dir<'a> {
    sb: &'a [u8],
    dino: u64,
    draw: &'a [u8],
    dir: &'a Inode,
    blocks: Vec<u64>,
}

/// The way down the index: per index block (logical block, offset of its entries, entry taken),
/// and the logical block of the leaf.
struct Way {
    path: Vec<(u32, usize, usize)>,
    leaf: u32,
}

/// Size of the checksum tail of an index block (`dx_tail`) and of a directory block.
fn tails(csum: bool) -> (usize, usize) {
    if csum {
        (8, 12)
    } else {
        (0, 0)
    }
}

impl Ext4 {
    /// The checksum of an index block whose entries start at `off` (`dx_tail` after `limit`
    /// entries: crc32c over header and entries in use, the reserved word and a zero checksum).
    pub(super) fn dx_csum(&self, sb: &[u8], dino: u64, draw: &[u8], blk: &mut [u8], off: usize) {
        if !self.csum(sb) {
            return;
        }
        let (limit, count) = (le16(blk, off) as usize, le16(blk, off + 2) as usize);
        let t = off + limit * 8;
        if count > limit || t + 8 > blk.len() {
            return;
        }
        let mut c = crc32c(self.inode_seed(sb, dino, draw), &blk[..off + count * 8]);
        c = crc32c(c, &blk[t..t + 4]);
        c = crc32c(c, &[0u8; 4]);
        put32(blk, t + 4, c as u64);
    }

    /// The checksum tail of a directory block made here (records end before it).
    pub(super) fn with_tail(&self, sb: &[u8], dino: u64, draw: &[u8], mut blk: Vec<u8>) -> Vec<u8> {
        if self.csum(sb) {
            let t = blk.len() - 12;
            blk[t..].fill(0);
            put16(&mut blk, t + 4, 12);
            blk[t + 7] = 0xDE;
            self.dir_tail_csum(sb, dino, draw, &mut blk);
        }
        blk
    }

    /// Adds `name` → `(ino, ftype)` to the indexed directory `dino` (see the module). `Ok(false)`:
    /// the directory has no index any more, the caller adds the entry the linear way.
    pub(super) fn htree_add(&self, sb: &[u8], dino: u64, draw: &[u8], dir: &Inode, name: &str, (ino, ftype): (u64, u8)) -> WResult<bool> {
        let d = Dir { sb, dino, draw, dir, blocks: self.dir_blocks(dir).ok_or(READ_FAILED)? };
        let root = self.block(*d.blocks.first().ok_or(READ_FAILED)?)?;
        let seed = [0xEC, 0xF0, 0xF4, 0xF8].map(|o| le32(sb, o) as u32);
        let hasher = |version| Hasher { version, unsigned: le32(sb, 0x160) & 2 != 0, seed };
        // case folding hashes the folded name: not done here
        let indexed = htree::root(&root).filter(|_| dir.flags & 0x4000_0000 == 0);
        let found = indexed.and_then(|(version, levels, off)| {
            let h = hasher(version);
            Some((h.hash(name.as_bytes())?, h, levels, off))
        });
        let Some((hash, h, levels, off)) = found else { return self.unindex_for(&d) };
        let Some(way) = self.dx_walk(&d, root, off, levels, hash)? else { return self.unindex_for(&d) };
        let leaf_p = d.blocks[way.leaf as usize];
        let mut leaf = self.block(leaf_p)?;
        let end = self.bs as usize - tails(self.csum(sb)).1;
        let Some(s) = dirent::slot(&leaf, end, dirent::entry_len(name.len())) else {
            return self.dx_split(&d, &h, way, &leaf, (ino as u32, ftype, name.as_bytes()));
        };
        let (no, nrec) = s.new_entry();
        if s.used != 0 {
            put16(&mut leaf, s.at + 4, s.used as u64);
        }
        put32(&mut leaf, no, ino);
        put16(&mut leaf, no + 4, nrec as u64);
        leaf[no + 6] = name.len() as u8;
        leaf[no + 7] = ftype;
        leaf[no + 8..no + 8 + name.len()].copy_from_slice(name.as_bytes());
        self.dir_tail_csum(sb, dino, draw, &mut leaf);
        self.put_block(leaf_p, &leaf)?;
        Ok(true)
    }

    /// The index goes; `Ok(false)` for [`Ext4::htree_add`].
    fn unindex_for(&self, d: &Dir) -> WResult<bool> {
        self.unindex(d.sb, d.dino, d.draw, d.dir)?;
        Ok(false)
    }

    /// Down the index from the root (`root`, entries at `off`, `levels` index levels below it) to
    /// the leaf whose hash range holds `hash`. `None`: an index block is broken or names a block
    /// past the directory.
    fn dx_walk(&self, d: &Dir, root: Vec<u8>, off: usize, levels: u8, hash: u32) -> WResult<Option<Way>> {
        let tail = tails(self.csum(d.sb)).0;
        let mut path = Vec::new();
        let (mut lblk, mut blk, mut off) = (0u32, root, off);
        loop {
            let found = htree::counts(&blk, off, tail).and_then(|(_, count)| {
                let i = htree::find(&blk, off, count, hash)?;
                Some((i, htree::entry(&blk, off, i)?.1))
            });
            let Some((i, child)) = found.filter(|&(_, c)| (c as usize) < d.blocks.len()) else { return Ok(None) };
            path.push((lblk, off, i));
            if path.len() > levels as usize {
                return Ok(Some(Way { path, leaf: child }));
            }
            let node = self.block(d.blocks[child as usize])?;
            if !htree::is_node(&node) {
                return Ok(None);
            }
            (lblk, blk, off) = (child, node, 8);
        }
    }

    /// The full leaf of `way` (bytes `leaf`) with the new entry `add` split at a hash boundary
    /// into itself and a new block at the end, the index above it updated ([`Ext4::dx_insert`]),
    /// every index block's checksum renewed, all written as one new copy of the directory.
    fn dx_split(&self, d: &Dir, h: &Hasher, way: Way, leaf: &[u8], add: (u32, u8, &[u8])) -> WResult<bool> {
        let bs = self.bs as usize;
        let (tail, dtail) = tails(self.csum(d.sb));
        let end = bs - dtail;
        let mut items = htree::live(leaf, end).unwrap_or_default();
        items.push((add.0, add.1, Vec::from(add.2)));
        let hashed: Option<Vec<(u32, usize, usize)>> = items.iter().enumerate().map(|(k, it)| Some((h.hash(&it.2)?, dirent::entry_len(it.2.len()), k))).collect();
        let Some(mut sorted) = hashed else { return self.unindex_for(d) };
        sorted.sort_unstable();
        let pairs: Vec<(u32, usize)> = sorted.iter().map(|e| (e.0, e.1)).collect();
        let part = |r: &[(u32, usize, usize)]| r.iter().map(|e| (items[e.2].0, items[e.2].1, items[e.2].2.as_slice())).collect::<Vec<_>>();
        let packed = htree::split_at(&pairs).and_then(|k| Some((sorted[k].0, htree::pack(&part(&sorted[..k]), end, bs)?, htree::pack(&part(&sorted[k..]), end, bs)?)));
        let mut data = self.read_res(d.dir, 64 << 20).ok_or(READ_FAILED)?;
        if data.len() != d.blocks.len() * bs {
            return Err(READ_FAILED);
        }
        let done = packed.and_then(|(split_hash, lower, upper)| {
            let new_leaf = (data.len() / bs) as u32;
            data[way.leaf as usize * bs..][..bs].copy_from_slice(&self.with_tail(d.sb, d.dino, d.draw, lower));
            data.extend_from_slice(&self.with_tail(d.sb, d.dino, d.draw, upper));
            Self::dx_insert(&mut data, bs, tail, &way.path, way.path.len() - 1, split_hash, new_leaf)
        });
        if done.is_none() {
            return self.unindex_for(d);
        }
        // checksums of every index block (cheap, and a moved entry changes more than one)
        for l in 0..data.len() / bs {
            let blk = &mut data[l * bs..][..bs];
            let off = if l == 0 { htree::root(blk).map(|r| r.2) } else { htree::is_node(blk).then_some(8) };
            if let Some(off) = off {
                self.dx_csum(d.sb, d.dino, d.draw, blk, off);
            }
        }
        self.set_data(d.dino, &data)?;
        Ok(true)
    }

    /// Puts the index entry `(hash, block)` after entry `path[depth].2` of the index block
    /// `path[depth]` (logical block, entries' offset, entry taken) in the directory's bytes `data`.
    /// A full index block below the root is split, its upper half going to a new block at the end
    /// (an entry for that in the level above); a full root gets a level below it (all its entries
    /// move to a new index block, the root keeps one entry for it) – as Linux, up to the two
    /// levels a directory without `largedir` has. `None` beyond that.
    fn dx_insert(data: &mut Vec<u8>, bs: usize, tail: usize, path: &[(u32, usize, usize)], depth: usize, hash: u32, block: u32) -> Option<()> {
        let (lblk, off, at) = path[depth];
        let range = lblk as usize * bs..(lblk as usize + 1) * bs;
        let (limit, count) = htree::counts(&data[range.clone()], off, tail)?;
        if count < limit {
            return htree::insert(&mut data[range], off, at, hash, block);
        }
        let list = htree::entries(&data[range.clone()], off, tail)?;
        let new_l = (data.len() / bs) as u32;
        if depth == 0 {
            // the root is full: a level below it, unless it has one already
            if data[30] != 0 {
                return None;
            }
            let mut node = htree::node(bs, tail, &list)?;
            htree::insert(&mut node, 8, at, hash, block)?;
            data.extend_from_slice(&node);
            data[30] = 1;
            return htree::set_entries(&mut data[range], off, &[(0, new_l)]);
        }
        // an index block below the root: split in halves, an entry for the upper one above
        let half = count / 2;
        let mut upper = htree::node(bs, tail, &list[half..])?;
        let mut lower = data[range.clone()].to_vec();
        htree::set_entries(&mut lower, off, &list[..half])?;
        if at >= half {
            htree::insert(&mut upper, 8, at - half, hash, block)?;
        } else {
            htree::insert(&mut lower, off, at, hash, block)?;
        }
        data[range].copy_from_slice(&lower);
        data.extend_from_slice(&upper);
        Self::dx_insert(data, bs, tail, path, depth - 1, list[half].0, new_l)
    }

    /// Takes the index of directory `dino` away: the root keeps `.` and `..` with `..` reaching to
    /// the end of its records, every index block becomes an empty directory block (each with its
    /// checksum tail), then the inode loses the index flag. Linux and e2fsck read such a directory
    /// linearly (Linux also when a stop came between: an index it cannot use is searched linearly).
    pub(super) fn unindex(&self, sb: &[u8], dino: u64, draw: &[u8], dir: &Inode) -> WResult<()> {
        let bs = self.bs as usize;
        let end = bs - tails(self.csum(sb)).1;
        let blocks = self.dir_blocks(dir).ok_or(READ_FAILED)?;
        let first = *blocks.first().ok_or(READ_FAILED)?;
        let mut root = self.block(first)?;
        let dotdot = le16(&root, 16) as usize;
        if le16(&root, 4) != 12 || root[18] != 2 || &root[20..22] != b".." || dotdot + 12 != bs {
            return Err(READ_FAILED);
        }
        put16(&mut root, 16, (end - 12) as u64);
        root[24..].fill(0);
        let root = self.with_tail(sb, dino, draw, root);
        self.put_block(first, &root)?;
        let empty = htree::pack(&[], end, bs).ok_or(READ_FAILED)?;
        for &b in &blocks[1..] {
            if htree::is_node(&self.block(b)?) {
                self.put_block(b, &self.with_tail(sb, dino, draw, empty.clone()))?;
            }
        }
        let mut raw = self.get_raw(dino)?;
        let flags = le32(&raw, 32) & !0x1000;
        put32(&mut raw, 32, flags);
        self.put_inode(dino, &mut raw)
    }
}
