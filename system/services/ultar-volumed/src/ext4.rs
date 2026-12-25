//! A new, empty ext4 file system (board DisksFormat, OFFEN-PLAN 9.13) as `mke2fs -t ext4` makes it:
//! 4 KiB blocks, one block group per 32768 blocks, extents, file types in folders, sparse
//! superblock copies, checksums of all metadata (`metadata_csum`: the inode tables of all groups
//! but the first need not be written, the kernel zeroes them later), a journal – a drive that is
//! pulled out or a power cut leaves no half change – and room for the descriptors of more groups
//! (`resize_inode`), so that it can grow with its partition ([`crate::growth`]). Root folder and
//! `lost+found` as `mke2fs` makes them. The caller has erased the drive before (`format.rs`).

use std::io::{Seek, SeekFrom, Write};
use ultar_ext4grow::crc32c;

use crate::format::{zero, FormatError};

const BLOCK: u64 = 4096;
const PER_GROUP: u64 = 32768;
const INODE_SIZE: u64 = 256;
/// Group descriptors in a block.
const DESCRIPTORS: u64 = BLOCK / 32;
/// Bytes of the drive per inode (as `mke2fs` for a default file system).
const BYTES_PER_INODE: u64 = 16384;
/// Most characters of an ext4 volume name (16 bytes).
pub const MAX_LABEL: usize = 16;
/// The smallest drive given ext4.
pub const MIN_SIZE: u64 = 8 << 20;
const ROOT: u32 = 2;
const RESIZE: u32 = 7;
const JOURNAL: u32 = 8;
const LOST: u32 = 11;

fn put(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}
fn p16(b: &mut [u8], at: usize, v: u16) {
    put(b, at, &v.to_le_bytes());
}
fn p32(b: &mut [u8], at: usize, v: u32) {
    put(b, at, &v.to_le_bytes());
}

/// Group `g` keeps a copy of the superblock: 0, 1 and the powers of 3, 5 and 7.
fn has_super(g: u64) -> bool {
    if g <= 1 {
        return true;
    }
    [3u64, 5, 7].iter().any(|base| {
        let mut p = *base;
        while p < g {
            p *= base;
        }
        p == g
    })
}

/// Blocks of the journal: as `mke2fs` chooses them, and never more than half a group (one run).
fn journal_blocks(blocks: u64) -> u64 {
    match blocks {
        0..8192 => 0,
        8192..32_768 => 1024,
        32_768..262_144 => 4096,
        262_144..524_288 => 8192,
        _ => 16_384,
    }
}

/// Where everything lies.
struct Layout {
    blocks: u64,
    groups: u64,
    per_group_inodes: u64,
    gdt_blocks: u64,
    /// Blocks kept for the descriptors of more groups.
    reserved: u64,
    itable_blocks: u64,
}

impl Layout {
    fn of(size: u64) -> Result<Layout, FormatError> {
        if size < MIN_SIZE {
            return Err(FormatError::TooSmall);
        }
        let mut blocks = (size / BLOCK).min(u64::from(u32::MAX));
        let inodes = (size / BYTES_PER_INODE).max(16);
        let per_group = inodes.div_ceil(blocks.div_ceil(PER_GROUP));
        let per_group = per_group.div_ceil(16).clamp(1, 2048) * 16;
        loop {
            let l = Layout::with(blocks, per_group);
            let last = l.groups - 1;
            // a last group too small for its own bitmaps and inode table is left out
            if last == 0 || l.size_of(last) >= l.used(last) + 64 {
                return Ok(l);
            }
            blocks = last * PER_GROUP;
        }
    }

    fn with(blocks: u64, per_group_inodes: u64) -> Layout {
        let groups = blocks.div_ceil(PER_GROUP);
        let gdt_blocks = groups.div_ceil(DESCRIPTORS);
        // a file system 1024 times as big, as mke2fs leaves it; one block names them all
        let most = blocks.saturating_mul(1024).min(u64::from(u32::MAX));
        let more = most.div_ceil(PER_GROUP).div_ceil(DESCRIPTORS);
        Layout {
            blocks,
            groups,
            per_group_inodes,
            gdt_blocks,
            reserved: (more - gdt_blocks).min(BLOCK / 4),
            itable_blocks: per_group_inodes * INODE_SIZE / BLOCK,
        }
    }

    fn start(&self, g: u64) -> u64 {
        g * PER_GROUP
    }
    fn size_of(&self, g: u64) -> u64 {
        (self.blocks - self.start(g)).min(PER_GROUP)
    }
    /// First block after the superblock copy, the descriptors and the room for more in group `g`.
    fn meta(&self, g: u64) -> u64 {
        match has_super(g) {
            true => self.start(g) + 1 + self.gdt_blocks + self.reserved,
            false => self.start(g),
        }
    }
    fn block_bitmap(&self, g: u64) -> u64 {
        self.meta(g)
    }
    fn inode_bitmap(&self, g: u64) -> u64 {
        self.meta(g) + 1
    }
    fn itable(&self, g: u64) -> u64 {
        self.meta(g) + 2
    }
    /// Blocks of group `g` in use by its own parts.
    fn used(&self, g: u64) -> u64 {
        self.itable(g) + self.itable_blocks - self.start(g)
    }
    /// The first blocks of files, in group 0: the root folder, `lost+found`, the block that names
    /// the room for more descriptors, the journal (its first block, its blocks).
    fn root(&self) -> u64 {
        self.used(0)
    }
    fn resize(&self) -> u64 {
        self.root() + 2
    }
    fn journal(&self) -> (u64, u64) {
        let first = self.resize() + u64::from(self.reserved > 0);
        (first, journal_blocks(self.blocks))
    }
    /// Blocks of group 0 in use.
    fn used_first(&self) -> u64 {
        self.journal().0 + self.journal().1
    }
    /// Groups that keep copies of the superblock and the descriptors.
    fn backups(&self) -> impl Iterator<Item = u64> {
        (1..self.groups).filter(|g| has_super(*g))
    }
}

/// The new file system: its layout, its id, its name, when it was made.
struct Fresh<'a> {
    l: Layout,
    uuid: &'a [u8; 16],
    name: [u8; MAX_LABEL],
    now: u32,
    /// Where every checksum begins.
    seed: u32,
}

/// Where an inode's blocks are.
enum At {
    /// One run: its first block, its blocks.
    Run(u64, u64),
    /// Holes only, up to a double indirect block (the room for descriptors).
    Room(u64),
}

/// Whose the new drive's root folder is, and its mode: the group of the person's files on an Ultar
/// device (`userfiles`, rootfs/etc/ultar/ids.toml; what is made in the folder stays with that
/// group) and the first person of another Linux computer. In a root folder of root's nobody who
/// formatted the drive in a window could put anything.
const PERSON: ((u16, u16), u16) = ((1000, 836), 0o2775);
/// `lost+found` is root's alone.
const ROOTS: ((u16, u16), u16) = ((0, 0), 0o700);

/// What an inode says: owner and group, mode, links, bytes, blocks of 512 bytes.
struct Node {
    owner: (u16, u16),
    mode: u16,
    links: u16,
    size: u64,
    sectors: u64,
    at: At,
}

impl Fresh<'_> {
    fn inode(&self, ino: u32, node: &Node) -> Vec<u8> {
        let mut i = vec![0u8; INODE_SIZE as usize];
        p16(&mut i, 0, node.mode);
        p16(&mut i, 2, node.owner.0);
        p16(&mut i, 24, node.owner.1);
        p32(&mut i, 4, node.size as u32);
        for at in [8, 12, 16] {
            p32(&mut i, at, self.now);
        }
        p16(&mut i, 26, node.links);
        p32(&mut i, 28, node.sectors as u32);
        match node.at {
            At::Run(first, blocks) => {
                p32(&mut i, 32, 0x80000); // EXT4_EXTENTS_FL
                p16(&mut i, 40, 0xF30A); // extent header: magic, 1 entry, room for 4, depth 0
                p16(&mut i, 42, 1);
                p16(&mut i, 44, 4);
                p16(&mut i, 56, blocks as u16); // the extent from file block 0
                p32(&mut i, 60, first as u32);
            }
            At::Room(block) => p32(&mut i, 40 + 13 * 4, block as u32),
        }
        p32(&mut i, 108, (node.size >> 32) as u32);
        p16(&mut i, 116, (node.sectors >> 32) as u16);
        p16(&mut i, 128, 32); // i_extra_isize
        let sum = crc32c(self.of_inode(ino), &i);
        p16(&mut i, 124, sum as u16);
        p16(&mut i, 130, (sum >> 16) as u16);
        i
    }

    /// Where the checksums of inode `ino` and of its folder blocks begin (its generation is 0).
    fn of_inode(&self, ino: u32) -> u32 {
        crc32c(crc32c(self.seed, &ino.to_le_bytes()), &[0; 4])
    }

    /// The block of the folder `ino` with `entries` (inode, name), its checksum at the end.
    fn folder(&self, ino: u32, entries: &[(u32, &[u8])]) -> Vec<u8> {
        let (mut b, end) = (vec![0u8; BLOCK as usize], BLOCK as usize - 12);
        let mut at = 0;
        for (n, (inode, name)) in entries.iter().enumerate() {
            let len = match n + 1 == entries.len() {
                true => end - at,
                false => (8 + name.len()).next_multiple_of(4),
            };
            p32(&mut b, at, *inode);
            p16(&mut b, at + 4, len as u16);
            b[at + 6] = name.len() as u8;
            b[at + 7] = 2; // a folder
            put(&mut b, at + 8, name);
            at += len;
        }
        p16(&mut b, end + 4, 12);
        b[end + 7] = 0xDE;
        let sum = crc32c(self.of_inode(ino), &b[..end]);
        p32(&mut b, end + 8, sum);
        b
    }

    /// The superblock (1024 bytes) for group `g`'s copy.
    fn superblock(&self, g: u64, free_blocks: u64, free_inodes: u64) -> Vec<u8> {
        let l = &self.l;
        let mut s = vec![0u8; 1024];
        p32(&mut s, 0, (l.groups * l.per_group_inodes) as u32);
        p32(&mut s, 4, l.blocks as u32);
        p32(&mut s, 12, free_blocks as u32);
        p32(&mut s, 16, free_inodes as u32);
        p32(&mut s, 24, 2); // 1024 << 2 = 4096
        p32(&mut s, 28, 2);
        p32(&mut s, 32, PER_GROUP as u32);
        p32(&mut s, 36, PER_GROUP as u32);
        p32(&mut s, 40, l.per_group_inodes as u32);
        p32(&mut s, 48, self.now); // last written
        p16(&mut s, 54, u16::MAX); // no check by mount count
        p16(&mut s, 56, 0xEF53);
        p16(&mut s, 58, 1); // cleanly unmounted
        p16(&mut s, 60, 1); // errors: continue
        p32(&mut s, 64, self.now); // last checked
        p32(&mut s, 76, 1); // dynamic revision
        p32(&mut s, 84, LOST); // first ordinary inode
        p16(&mut s, 88, INODE_SIZE as u16);
        p16(&mut s, 90, g as u16);
        let (_, journal) = l.journal();
        // compat: journal, room to grow
        let compat = u32::from(journal > 0) << 2 | u32::from(l.reserved > 0) << 4;
        p32(&mut s, 92, compat);
        p32(&mut s, 96, 0x2 | 0x40); // incompat: file types, extents
                                     // read-only compatible: sparse, large files, dir nlink, extra isize, checksums
        p32(&mut s, 100, 0x1 | 0x2 | 0x20 | 0x40 | 0x400);
        put(&mut s, 104, self.uuid);
        put(&mut s, 120, &self.name);
        p16(&mut s, 206, l.reserved as u16);
        if journal > 0 {
            p32(&mut s, 224, JOURNAL);
            // a copy of what its inode says of its blocks
            s[253] = 1;
            put(&mut s, 268, &self.journal_inode()[40..100]);
            p32(&mut s, 268 + 16 * 4, (journal * BLOCK) as u32);
        }
        // hash seed of the folder index and its kind (half MD4)
        let mut seed = *self.uuid;
        seed.reverse();
        put(&mut s, 236, &seed);
        s[252] = 1;
        p32(&mut s, 264, self.now); // made
        p16(&mut s, 348, 32);
        p16(&mut s, 350, 32);
        p32(&mut s, 352, 1); // signed folder hash
        s[373] = 1; // checksums: CRC32C
        let sum = crc32c(!0, &s[..1020]);
        p32(&mut s, 1020, sum);
        s
    }

    fn journal_inode(&self) -> Vec<u8> {
        let (first, blocks) = self.l.journal();
        let node = Node {
            owner: (0, 0),
            mode: 0o100_600,
            links: 1,
            size: blocks * BLOCK,
            sectors: blocks * (BLOCK / 512),
            at: At::Run(first, blocks),
        };
        self.inode(JOURNAL, &node)
    }

    /// The inode that holds the room for more descriptors: a file with holes only, whose double
    /// indirect block names that room.
    fn resize_inode(&self) -> Vec<u8> {
        let per_block = BLOCK / 4;
        let copies = 1 + self.l.backups().count() as u64;
        let node = Node {
            owner: (0, 0),
            mode: 0o100_600,
            links: 1,
            size: (per_block * per_block + per_block + 12) * BLOCK,
            sectors: (1 + self.l.reserved * copies) * (BLOCK / 512),
            at: At::Room(self.l.resize()),
        };
        self.inode(RESIZE, &node)
    }

    /// A folder of one block at `block`: whose it is and its mode, its links.
    fn folder_inode(
        &self,
        ino: u32,
        (owner, mode): ((u16, u16), u16),
        links: u16,
        block: u64,
    ) -> Vec<u8> {
        let node = Node {
            owner,
            mode: 0o040_000 | mode,
            links,
            size: BLOCK,
            sectors: BLOCK / 512,
            at: At::Run(block, 1),
        };
        self.inode(ino, &node)
    }
}

/// Writes `bytes` at block `block` of `drive`.
fn put_block(drive: &mut (impl Write + Seek), block: u64, bytes: &[u8]) -> Result<(), FormatError> {
    drive
        .seek(SeekFrom::Start(block * BLOCK))
        .map_err(|_| FormatError::Io)?;
    drive.write_all(bytes).map_err(|_| FormatError::Io)
}

/// A bitmap block: bits `0..used` and every bit from `end` on set.
fn bitmap(used: u64, end: u64) -> Vec<u8> {
    let mut bits = vec![0u8; BLOCK as usize];
    for b in (0..used).chain(end..BLOCK * 8) {
        bits[(b / 8) as usize] |= 1 << (b % 8);
    }
    bits
}

impl Fresh<'_> {
    /// The bitmaps of every group and the group descriptors; returns the descriptors and the
    /// free blocks and inodes in all.
    fn groups(&self, drive: &mut (impl Write + Seek)) -> Result<(Vec<u8>, u64, u64), FormatError> {
        let l = &self.l;
        let mut gdt = vec![0u8; (l.gdt_blocks * BLOCK) as usize];
        let (mut free_blocks, mut free_inodes) = (0, 0);
        for g in 0..l.groups {
            // group 0 holds the first files and the reserved inodes
            let (used, inodes_used) = match g {
                0 => (l.used_first(), u64::from(LOST)),
                _ => (l.used(g), 0),
            };
            let free = l.size_of(g) - used;
            let inodes = l.per_group_inodes - inodes_used;
            free_blocks += free;
            free_inodes += inodes;
            let blocks = bitmap(used, l.size_of(g));
            let nodes = bitmap(inodes_used, l.per_group_inodes);
            put_block(drive, l.block_bitmap(g), &blocks)?;
            put_block(drive, l.inode_bitmap(g), &nodes)?;
            let d = &mut gdt[(g * 32) as usize..(g * 32 + 32) as usize];
            p32(d, 0, l.block_bitmap(g) as u32);
            p32(d, 4, l.inode_bitmap(g) as u32);
            p32(d, 8, l.itable(g) as u32);
            p16(d, 12, free as u16);
            p16(d, 14, inodes as u16);
            p16(d, 16, if g == 0 { 2 } else { 0 });
            // group 0's inode table is written now (zeroed); the others are left to the kernel
            p16(d, 18, if g == 0 { 0x4 } else { 0x1 });
            let nodes = &nodes[..(l.per_group_inodes / 8) as usize];
            p16(d, 24, crc32c(self.seed, &blocks) as u16);
            p16(d, 26, crc32c(self.seed, nodes) as u16);
            p16(d, 28, inodes as u16);
            let sum = crc32c(crc32c(self.seed, &(g as u32).to_le_bytes()), d);
            p16(d, 30, sum as u16);
        }
        Ok((gdt, free_blocks, free_inodes))
    }

    /// Group 0's inode table and the first blocks of files behind it.
    fn files(&self, drive: &mut (impl Write + Seek)) -> Result<(), FormatError> {
        let l = &self.l;
        let mut table = vec![0u8; (l.itable_blocks * BLOCK) as usize];
        let at = |ino: u32| ((ino - 1) as usize) * INODE_SIZE as usize;
        // the reserved ones nobody uses have a checksum too
        for ino in 1..LOST {
            let sum = crc32c(self.of_inode(ino), &[0; INODE_SIZE as usize]);
            p16(&mut table, at(ino) + 124, sum as u16);
        }
        let (root, lost) = (l.root(), l.root() + 1);
        let of_root = self.folder_inode(ROOT, PERSON, 3, root);
        let of_lost = self.folder_inode(LOST, ROOTS, 2, lost);
        put(&mut table, at(ROOT), &of_root);
        put(&mut table, at(LOST), &of_lost);
        if l.reserved > 0 {
            put(&mut table, at(RESIZE), &self.resize_inode());
            self.room(drive)?;
        }
        if l.journal().1 > 0 {
            put(&mut table, at(JOURNAL), &self.journal_inode());
            self.empty_journal(drive)?;
        }
        put_block(drive, l.itable(0), &table)?;
        let dots: [(u32, &[u8]); 3] = [(ROOT, b"."), (ROOT, b".."), (LOST, b"lost+found")];
        put_block(drive, root, &self.folder(ROOT, &dots))?;
        let dots: [(u32, &[u8]); 2] = [(LOST, b"."), (ROOT, b"..")];
        put_block(drive, lost, &self.folder(LOST, &dots))
    }

    /// The blocks kept for descriptors: each names its copies in the groups that keep them.
    fn room(&self, drive: &mut (impl Write + Seek)) -> Result<(), FormatError> {
        let l = &self.l;
        let mut all = vec![0u8; BLOCK as usize];
        for n in l.gdt_blocks..l.gdt_blocks + l.reserved {
            let block = 1 + n;
            p32(&mut all, (n * 4 % BLOCK) as usize, block as u32);
            let mut copies = vec![0u8; BLOCK as usize];
            for (k, g) in l.backups().enumerate() {
                p32(&mut copies, k * 4, (block + l.start(g)) as u32);
            }
            put_block(drive, block, &copies)?;
        }
        put_block(drive, l.resize(), &all)
    }

    /// An empty journal (JBD2; its numbers are big-endian). All of it is written: nothing of an
    /// older one may look like a change of this one.
    fn empty_journal(&self, drive: &mut (impl Write + Seek)) -> Result<(), FormatError> {
        let (first, blocks) = self.l.journal();
        zero(drive, first * BLOCK, (first + blocks) * BLOCK, &mut |_| {})?;
        let mut b = vec![0u8; 1024];
        let mut say = |at: usize, v: u32| put(&mut b, at, &v.to_be_bytes());
        say(0, 0xC03B_3998);
        say(4, 4); // its superblock
        say(12, BLOCK as u32);
        say(16, blocks as u32);
        say(20, 1); // the first block of its log
        say(24, 1); // the number of the first change
        say(64, 1); // one file system uses it
        put_block(drive, first, &b)
    }
}

/// The volume name: at most [`MAX_LABEL`] bytes of whole characters.
fn name_of(label: &str) -> [u8; MAX_LABEL] {
    let mut name = [0u8; MAX_LABEL];
    let wanted = label.trim();
    let mut n = wanted.len().min(MAX_LABEL);
    while !wanted.is_char_boundary(n) {
        n -= 1;
    }
    name[..n].copy_from_slice(&wanted.as_bytes()[..n]);
    name
}

/// Writes an empty ext4 file system named `label` on `drive` (`size` bytes).
pub fn format<D: Write + Seek>(
    drive: &mut D,
    size: u64,
    label: &str,
    uuid: [u8; 16],
    now: u32,
) -> Result<(), FormatError> {
    let new = Fresh {
        l: Layout::of(size)?,
        uuid: &uuid,
        name: name_of(label),
        now,
        seed: crc32c(!0, &uuid),
    };
    let (gdt, free_blocks, free_inodes) = new.groups(drive)?;
    new.files(drive)?;
    for g in [0].into_iter().chain(new.l.backups()) {
        let sb = new.superblock(g, free_blocks, free_inodes);
        let mut first = vec![0u8; BLOCK as usize];
        // group 0 keeps its superblock 1024 bytes into the block (boot sector before it)
        let off = if g == 0 { 1024 } else { 0 };
        put(&mut first, off, &sb);
        put_block(drive, new.l.start(g), &first)?;
        put_block(drive, new.l.start(g) + 1, &gdt)?;
    }
    drive.flush().map_err(|_| FormatError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts() {
        assert!(has_super(0) && has_super(1) && has_super(9) && has_super(25) && has_super(49));
        assert!(!has_super(2) && !has_super(4) && !has_super(10));
        let small = Layout::of(64 << 20).unwrap();
        assert_eq!((small.groups, small.blocks), (1, 16384));
        assert_eq!(small.per_group_inodes, 4096);
        let big = Layout::of(32 << 30).unwrap();
        assert_eq!(big.groups, 256);
        assert_eq!(big.per_group_inodes, 8192);
        assert!(Layout::of(4 << 20).is_err());
        // room for the descriptors of a file system 1024 times as big, at most one block of names
        assert_eq!((small.gdt_blocks, small.reserved), (1, 3));
        assert_eq!((big.gdt_blocks, big.reserved), (2, 1022));
        let journal = |size| Layout::of(size).unwrap().journal().1;
        assert_eq!([journal(16 << 20), journal(64 << 20)], [0, 1024]);
        assert_eq!([journal(1 << 30), journal(1 << 40)], [8192, 16_384]);
    }

    #[test]
    fn a_last_group_without_room_is_left_out() {
        // 129 groups would need a second block of descriptors; the last has room for nothing
        let l = Layout::of((128 * PER_GROUP + 100) * BLOCK).unwrap();
        assert_eq!((l.groups, l.gdt_blocks), (128, 1));
        assert_eq!(l.blocks, 128 * PER_GROUP);
    }
}
