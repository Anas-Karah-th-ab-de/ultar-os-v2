//! Inodes taken from the groups, and what happens when a group cannot be read.
//!
//! A block of an inode table is read only when an inode in it is in use, as Linux does (`__ext4_get_inode_loc`); else
//! it begins with zeros and is written whole. Nobody writes the tables of a new group: a file system that was grown
//! (`ultar-ext4grow`, the installer's way to fill the disk) or made by a mke2fs that leaves them out. On a used disk
//! there are bytes of its former life, and behind the checksums per block (`crypt.rs`) they cannot be read at all.
//! Until 25.12.2026 the first inode of such a block was put into what was read there: with the 32 768 inodes of the
//! medium's four groups in use, an installed device could make no new file on `/data` any more (G1, `EIO`).

use super::{crc32c, le16, le32, put16, put32, Ext4, WResult, NO_SPACE, READ_FAILED};
use alloc::vec::Vec;

/// Blocks that cannot be read before a search gives up: then the disk is gone, not a place on it.
pub(super) const GIVE_UP: u32 = 8;

/// A group's descriptor: its block, the offset in it, the block's bytes.
type Desc = (u64, usize, Vec<u8>);

/// A free inode.
struct Place {
    /// Its place in the group.
    i: u64,
    /// The inode bitmap of the group.
    bitmap: Vec<u8>,
    /// No inode of its block of the table is in use: this one, to begin with zeros.
    fresh: Option<u64>,
}

impl Ext4 {
    /// `read`, which a search over the groups needs block `b` for. `None`: it cannot be read; that is said once, and until
    /// the next mount nobody looks there again. One bad block costs its group, never the whole disk. After `left` such
    /// blocks the error stays one.
    pub(super) fn if_readable<R>(&self, b: u64, left: &mut u32, read: impl FnOnce() -> WResult<R>) -> WResult<Option<R>> {
        if self.unreadable.lock().contains(&b) {
            return Ok(None);
        }
        match read() {
            Ok(r) => Ok(Some(r)),
            Err(e) if *left == 0 => Err(e),
            Err(_) => {
                *left -= 1;
                crate::heap::kernel(|| self.unreadable.lock().push(b));
                crate::kprintln!("[ext4] {}", crate::msg::ext4_block_skipped(self.disk, b));
                Ok(None)
            }
        }
    }

    /// The descriptor of group `g` for a search ([`Ext4::if_readable`]).
    pub(super) fn gd_if_readable(&self, g: u64, left: &mut u32) -> WResult<Option<Desc>> {
        self.if_readable(self.geo.desc_block(g * self.dsize / self.bs), left, || self.gd(g))
    }

    /// Takes a free inode (`dir`: for a folder). Its block of the table can be read. None left is no room, as on Linux
    /// (a program heard of a broken disk until 25.12.2026, `EIO`).
    pub(super) fn alloc_inode(&self, dir: bool) -> WResult<u64> {
        let sb = self.sb().ok_or(READ_FAILED)?;
        let mut left = GIVE_UP;
        for g in 0..self.groups(&sb) {
            let Some(desc) = self.gd_if_readable(g, &mut left)? else { continue };
            if Self::gd_field(&desc.2, desc.1, 14, 0x2E, self.dsize >= 64, 16) == 0 {
                continue;
            }
            if let Some(place) = self.free_place(&sb, g, &desc, &mut left)? {
                let ino = g * self.ipg + place.i + 1;
                self.take_place(sb, g, desc, place, dir)?;
                return Ok(ino);
            }
        }
        Err(NO_SPACE)
    }

    /// The first inode of group `g` that is free and whose block of the table can be used.
    fn free_place(&self, sb: &[u8], g: u64, (_, o, d): &Desc, left: &mut u32) -> WResult<Option<Place>> {
        let (ipg, wide) = (self.ipg, self.dsize >= 64);
        let at = Self::gd_field(d, *o, 4, 0x24, wide, 32);
        // INODE_UNINIT (a group a growth added): the bitmap on the disk was never written – all inodes free, the
        // bits past the group's inodes set
        let read = || {
            if le16(d, o + 18) & 1 == 0 {
                return self.block(at);
            }
            let mut b = alloc::vec![0u8; self.bs as usize];
            (ipg..self.bs * 8).for_each(|i| b[(i / 8) as usize] |= 1 << (i % 8));
            Ok(b)
        };
        let Some(bitmap) = self.if_readable(at, left, read)? else { return Ok(None) };
        let used = |i: u64| bitmap[(i / 8) as usize] & (1 << (i % 8)) != 0;
        let table = Self::gd_field(d, *o, 8, 0x28, wide, 32);
        let per = (self.bs / self.isize).max(1);
        // (the first ones of the file system are its own)
        let first_ino = if le32(sb, 76) >= 1 { le32(sb, 84) } else { 11 };
        let mut i = first_ino.saturating_sub(g * ipg + 1);
        while i < ipg {
            if used(i) {
                i += 1;
                continue;
            }
            let (from, b) = (i - i % per, table.checked_add(i / per).ok_or(READ_FAILED)?);
            let fresh = !(from..(from + per).min(ipg)).any(used);
            if fresh || self.if_readable(b, left, || self.with_block(b, |_| ()).ok_or(READ_FAILED))?.is_some() {
                return Ok(Some(Place { i, bitmap, fresh: fresh.then_some(b) }));
            }
            i = from + per;
        }
        Ok(None)
    }

    /// Marks the free inode `place` of group `g` used: its block of the table, the bitmap, the counts of the group and
    /// of the superblock `sb`.
    fn take_place(&self, mut sb: Vec<u8>, g: u64, (db, o, mut d): Desc, place: Place, dir: bool) -> WResult<()> {
        let (ipg, wide) = (self.ipg, self.dsize >= 64);
        let Place { i, bitmap: mut bm, fresh } = place;
        if let Some(b) = fresh {
            self.put_block(b, &alloc::vec![0u8; self.bs as usize])?;
        }
        bm[(i / 8) as usize] |= 1 << (i % 8);
        self.put_block(Self::gd_field(&d, o, 4, 0x24, wide, 32), &bm)?;
        let set = |d: &mut [u8], (low, high): (usize, usize), v: u64| {
            put16(d, o + low, v & 0xffff);
            if wide {
                put16(d, o + high, v >> 16);
            }
        };
        let flags = le16(&d, o + 18) & !1;
        put16(&mut d, o + 18, flags);
        let free = Self::gd_field(&d, o, 14, 0x2E, wide, 16) - 1;
        set(&mut d, (14, 0x2E), free);
        if dir {
            let folders = Self::gd_field(&d, o, 16, 0x30, wide, 16) + 1;
            set(&mut d, (16, 0x30), folders);
        }
        // the part of the table no inode of which was ever used shrinks
        if i + 1 > ipg.saturating_sub(Self::gd_field(&d, o, 28, 0x32, wide, 16)) {
            set(&mut d, (28, 0x32), ipg - (i + 1));
        }
        if self.csum(&sb) {
            set(&mut d, (26, 0x3A), crc32c(self.seed(&sb), &bm[..(ipg / 8) as usize]).into());
        }
        self.gd_csum(&sb, g, &mut d, o);
        self.put_block(db, &d)?;
        // the counters come from the disk: one that is already 0 stays 0 (found by tools/fuzz)
        let all = le32(&sb, 16).saturating_sub(1);
        put32(&mut sb, 16, all);
        self.write_sb(&mut sb).ok_or("Schreibfehler")
    }
}
