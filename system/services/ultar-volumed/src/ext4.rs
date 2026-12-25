//! A new, empty ext4 file system (board DisksFormat, OFFEN-PLAN 9.13): 4 KiB blocks, one
//! block group per 32768 blocks, extents, file types in folders, sparse superblock copies and
//! the checksum of the group descriptors (`uninit_bg`) – so the inode tables of all groups but
//! the first need not be written (the kernel zeroes them later); no journal. Root folder and
//! `lost+found` as `mke2fs` makes them. The caller has erased the drive before (`format.rs`).

use std::io::{Seek, SeekFrom, Write};

use crate::format::FormatError;

const BLOCK: u64 = 4096;
const PER_GROUP: u64 = 32768;
const INODE_SIZE: u64 = 256;
/// Bytes of the drive per inode (as `mke2fs` for a default file system).
const BYTES_PER_INODE: u64 = 16384;
/// Most characters of an ext4 volume name (16 bytes).
pub const MAX_LABEL: usize = 16;
/// The smallest drive given ext4.
pub const MIN_SIZE: u64 = 8 << 20;
const ROOT: u32 = 2;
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

/// CRC-16 (polynomial 0x8005, reflected) as ext4 uses it for `uninit_bg`.
fn crc16(mut crc: u16, data: &[u8]) -> u16 {
    for b in data {
        crc ^= u16::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xA001
            } else {
                crc >> 1
            };
        }
    }
    crc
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

/// Where everything lies.
struct Layout {
    blocks: u64,
    groups: u64,
    per_group_inodes: u64,
    gdt_blocks: u64,
    itable_blocks: u64,
}

impl Layout {
    fn of(size: u64) -> Result<Layout, FormatError> {
        if size < MIN_SIZE {
            return Err(FormatError::TooSmall);
        }
        let mut blocks = (size / BLOCK).min(u64::from(u32::MAX));
        let mut groups = blocks.div_ceil(PER_GROUP);
        let inodes = (size / BYTES_PER_INODE).max(16);
        let per_group_inodes = inodes.div_ceil(groups).div_ceil(16).clamp(1, 2048) * 16;
        let itable_blocks = per_group_inodes * INODE_SIZE / BLOCK;
        let gdt_blocks = (groups * 32).div_ceil(BLOCK);
        // a last group too small for its own bitmaps and inode table is left out
        let last = blocks - (groups - 1) * PER_GROUP;
        let overhead = if has_super(groups - 1) {
            1 + gdt_blocks
        } else {
            0
        } + 2
            + itable_blocks;
        if groups > 1 && last < overhead + 64 {
            groups -= 1;
            blocks = groups * PER_GROUP;
        }
        Ok(Layout {
            blocks,
            groups,
            per_group_inodes,
            gdt_blocks,
            itable_blocks,
        })
    }

    fn start(&self, g: u64) -> u64 {
        g * PER_GROUP
    }
    fn size_of(&self, g: u64) -> u64 {
        (self.blocks - self.start(g)).min(PER_GROUP)
    }
    /// First block after the superblock copy and the descriptors of group `g`.
    fn meta(&self, g: u64) -> u64 {
        self.start(g) + if has_super(g) { 1 + self.gdt_blocks } else { 0 }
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
}

/// Who may write on the new drive: the group of the person's files on an Ultar device (`userfiles`,
/// rootfs/etc/ultar/ids.toml; what is made in the folder stays with that group) and the first
/// person of another Linux computer. A root folder of root's could be written by nobody who
/// formatted the drive in a window.
const PERSON: (u16, u16, u16) = (0o2775, 1000, 836);

/// An inode of a folder with one block, mapped by one extent; mode, owner and group first.
fn dir_inode(
    (mode, uid, gid): (u16, u16, u16),
    links: u16,
    block: u64,
    now: u32,
) -> [u8; INODE_SIZE as usize] {
    let mut i = [0u8; INODE_SIZE as usize];
    p16(&mut i, 0, 0o040000 | mode);
    p16(&mut i, 2, uid);
    p16(&mut i, 24, gid);
    p32(&mut i, 4, BLOCK as u32);
    for at in [8, 12, 16] {
        p32(&mut i, at, now);
    }
    p16(&mut i, 26, links);
    p32(&mut i, 28, (BLOCK / 512) as u32);
    p32(&mut i, 32, 0x80000); // EXT4_EXTENTS_FL
                              // extent header: magic, 1 entry, room for 4, depth 0; then the extent
    p16(&mut i, 40, 0xF30A);
    p16(&mut i, 42, 1);
    p16(&mut i, 44, 4);
    p16(&mut i, 56, 1); // the extent: file block 0, one block, at `block`
    p32(&mut i, 60, block as u32);
    p16(&mut i, 128, 32); // i_extra_isize
    i
}

/// A folder entry; returns the next offset.
fn dirent(b: &mut [u8], at: usize, inode: u32, name: &[u8], rec: usize) -> usize {
    p32(b, at, inode);
    p16(b, at + 4, rec as u16);
    b[at + 6] = name.len() as u8;
    b[at + 7] = 2; // a folder
    put(b, at + 8, name);
    at + rec
}

/// The superblock (1024 bytes) for group `g`'s copy.
#[allow(clippy::too_many_arguments)]
fn superblock(
    l: &Layout,
    g: u64,
    free_blocks: u64,
    free_inodes: u64,
    label: &[u8],
    uuid: &[u8; 16],
    now: u32,
) -> Vec<u8> {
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
    p32(&mut s, 48, now); // last written
    p16(&mut s, 54, u16::MAX); // no check by mount count
    p16(&mut s, 56, 0xEF53);
    p16(&mut s, 58, 1); // cleanly unmounted
    p16(&mut s, 60, 1); // errors: continue
    p32(&mut s, 64, now); // last checked
    p32(&mut s, 76, 1); // dynamic revision
    p32(&mut s, 84, LOST); // first ordinary inode
    p16(&mut s, 88, INODE_SIZE as u16);
    p16(&mut s, 90, g as u16);
    p32(&mut s, 96, 0x2 | 0x40); // incompat: file types, extents
    p32(&mut s, 100, 0x1 | 0x2 | 0x10 | 0x20 | 0x40); // ro: sparse, large files, gdt csum, dir nlink, extra isize
    put(&mut s, 104, uuid);
    put(&mut s, 120, label);
    // hash seed of the folder index and its kind (half MD4)
    let mut seed = *uuid;
    seed.reverse();
    put(&mut s, 236, &seed);
    s[252] = 1;
    p32(&mut s, 264, now); // made
    p16(&mut s, 348, 32);
    p16(&mut s, 350, 32);
    p32(&mut s, 352, 1); // signed folder hash
    s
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

/// The bitmaps of every group and the group descriptors; returns the descriptors and the
/// free blocks and inodes in all.
fn groups(
    drive: &mut (impl Write + Seek),
    l: &Layout,
    uuid: &[u8; 16],
) -> Result<(Vec<u8>, u64, u64), FormatError> {
    let mut gdt = vec![0u8; (l.gdt_blocks * BLOCK) as usize];
    let (mut free_blocks, mut free_inodes) = (0, 0);
    for g in 0..l.groups {
        // group 0 holds the two folders' blocks and the reserved inodes
        let (used, inodes_used) = if g == 0 {
            (l.used(0) + 2, u64::from(LOST))
        } else {
            (l.used(g), 0)
        };
        let free = l.size_of(g) - used;
        free_blocks += free;
        free_inodes += l.per_group_inodes - inodes_used;
        put_block(drive, l.block_bitmap(g), &bitmap(used, l.size_of(g)))?;
        put_block(
            drive,
            l.inode_bitmap(g),
            &bitmap(inodes_used, l.per_group_inodes),
        )?;
        let d = &mut gdt[(g * 32) as usize..(g * 32 + 32) as usize];
        p32(d, 0, l.block_bitmap(g) as u32);
        p32(d, 4, l.inode_bitmap(g) as u32);
        p32(d, 8, l.itable(g) as u32);
        p16(d, 12, free as u16);
        p16(d, 14, (l.per_group_inodes - inodes_used) as u16);
        p16(d, 16, if g == 0 { 2 } else { 0 });
        // group 0's inode table is written now (zeroed); the others are left to the kernel
        p16(d, 18, if g == 0 { 0x4 } else { 0x1 });
        p16(d, 28, (l.per_group_inodes - inodes_used) as u16);
        let mut crc = crc16(0xFFFF, uuid);
        crc = crc16(crc, &(g as u32).to_le_bytes());
        crc = crc16(crc, &d[..30]);
        p16(d, 30, crc);
    }
    Ok((gdt, free_blocks, free_inodes))
}

/// Group 0's inode table with the root folder and `lost+found`, and their folder blocks (the
/// first blocks after the table).
fn folders(drive: &mut (impl Write + Seek), l: &Layout, now: u32) -> Result<(), FormatError> {
    let (root_block, lost_block) = (l.used(0), l.used(0) + 1);
    let mut table = vec![0u8; (l.itable_blocks * BLOCK) as usize];
    let at = |ino: u32| ((ino - 1) as usize) * INODE_SIZE as usize;
    put(&mut table, at(ROOT), &dir_inode(PERSON, 3, root_block, now));
    let roots = (0o700, 0, 0);
    put(&mut table, at(LOST), &dir_inode(roots, 2, lost_block, now));
    put_block(drive, l.itable(0), &table)?;
    let mut root = vec![0u8; BLOCK as usize];
    let mut o = dirent(&mut root, 0, ROOT, b".", 12);
    o = dirent(&mut root, o, ROOT, b"..", 12);
    dirent(&mut root, o, LOST, b"lost+found", BLOCK as usize - o);
    put_block(drive, root_block, &root)?;
    let mut lost = vec![0u8; BLOCK as usize];
    let o = dirent(&mut lost, 0, LOST, b".", 12);
    dirent(&mut lost, o, ROOT, b"..", BLOCK as usize - o);
    put_block(drive, lost_block, &lost)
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
    let l = Layout::of(size)?;
    let (gdt, free_blocks, free_inodes) = groups(drive, &l, &uuid)?;
    folders(drive, &l, now)?;
    let name = name_of(label);
    for g in (0..l.groups).filter(|g| has_super(*g)) {
        let sb = superblock(&l, g, free_blocks, free_inodes, &name, &uuid, now);
        let mut first = vec![0u8; BLOCK as usize];
        // group 0 keeps its superblock 1024 bytes into the block (boot sector before it)
        let off = if g == 0 { 1024 } else { 0 };
        put(&mut first, off, &sb);
        put_block(drive, l.start(g), &first)?;
        put_block(drive, l.start(g) + 1, &gdt)?;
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
        // CRC-16 of "123456789" (ARC)
        assert_eq!(crc16(0, b"123456789"), 0xBB3D);
    }
}
