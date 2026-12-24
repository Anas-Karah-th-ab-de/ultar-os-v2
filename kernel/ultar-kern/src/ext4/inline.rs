//! Files and folders whose bytes lie in their inode (`ultar_ext4::inline`, OFFEN-PLAN 3.9). They are read, and a
//! name is taken out of such a folder, where they are. What gets new content gets blocks, as every other file:
//! this writer makes no such inode, and Linux takes one with blocks everywhere. Before 24.12.2026 only the first 60
//! bytes were read (the rest was zeros), the entries of a folder from the wrong place, and writing ended with `EIO`.

use super::map::INLINE;
use super::{le32, put16, put32, Ext4, Inode, WResult, NOT_FOUND, READ_FAILED};
use alloc::vec::Vec;
use ultar_ext4::{dirent, inline};

/// An entry for a directory block: inode, type byte, name.
type Entry = (u64, u8, Vec<u8>);

/// Where the entries of a folder lie that is in its inode `raw`: behind the number of the folder above it, and
/// in the rest.
fn parts(raw: &[u8]) -> Option<[core::ops::Range<usize>; 2]> {
    Some([inline::HEAD_AT + inline::PARENT..inline::HEAD_AT + inline::HEAD, inline::rest(raw)?])
}

/// The entries in `data`, whole records one after the other, without `.` and `..`.
pub(super) fn entries(data: &[u8], out: &mut Vec<Entry>) {
    let mut o = 0usize;
    while o + 8 <= data.len() {
        let (ino, rec, len) = (le32(data, o), super::le16(data, o + 4) as usize, data[o + 6] as usize);
        if rec < 8 {
            break;
        }
        if let Some(name) = data.get(o + 8..o + 8 + len).filter(|n| ino != 0 && !matches!(*n, b"." | b"..")) {
            out.push((ino, data[o + 7], name.to_vec()));
        }
        o += rec;
    }
}

/// Takes the entry `name` out of the records in `data`; its inode number.
pub(super) fn cut_entry(data: &mut [u8], end: usize, name: &[u8]) -> Option<u64> {
    // a name length from the disk that reaches past the block does not match (it was a slice past the
    // block – a kernel stop, K-07)
    let f = dirent::find(data, end, name)?;
    match f.prev {
        Some(p) => {
            let rec = super::le16(data, p + 4) as usize;
            put16(data, p + 4, (rec + f.rec) as u64);
        }
        None => put32(data, f.at, 0),
    }
    Some(u64::from(f.ino))
}

impl Inode {
    /// The first `n` bytes of the content that lies in the inode: zeros behind what is stored (as Linux);
    /// `None`: the part of the inode that has them is broken.
    pub(super) fn inline(&self, n: usize) -> Option<Vec<u8>> {
        let rest = match &self.rest {
            None if n <= inline::HEAD => &[][..],
            rest => rest.as_deref()?,
        };
        let mut out = crate::mem::try_vec(n)?;
        for (to, from) in out.iter_mut().zip(self.block.iter().chain(rest)) {
            *to = *from;
        }
        Some(out)
    }

    /// The entries of a folder that lies in its inode.
    pub(super) fn inline_entries(&self) -> Option<Vec<Entry>> {
        let mut out = Vec::new();
        entries(&self.block[inline::PARENT..], &mut out);
        entries(self.rest.as_ref()?, &mut out);
        Some(out)
    }
}

impl Ext4 {
    /// Takes the content out of the raw inode, if it is there: an inode without blocks, to be given some. Only in
    /// memory – the disk has the old one until the new one is written over it.
    pub(super) fn empty_inline(&self, raw: &mut [u8]) -> WResult<()> {
        let flags = le32(raw, 32);
        if flags & INLINE != 0 {
            inline::take_out(raw).ok_or(READ_FAILED)?;
            put32(raw, 32, flags & !INLINE);
        }
        Ok(())
    }

    /// The first block of a folder: `.`, `..` and `entries`. `None`: they do not fit.
    pub(super) fn first_dir_block(&self, csum: bool, (ino, parent): (u64, u64), entries: &[Entry]) -> Option<Vec<u8>> {
        let bs = self.bs as usize;
        let end = if csum { bs - 12 } else { bs };
        let own = [(ino, 2, b".".to_vec()), (parent, 2, b"..".to_vec())];
        let mut blk = alloc::vec![0u8; bs];
        let (mut at, mut last) = (0, 0);
        for (ino, kind, name) in own.iter().chain(entries) {
            let len = dirent::entry_len(name.len());
            if at + len > end {
                return None;
            }
            put32(&mut blk, at, *ino);
            put16(&mut blk, at + 4, len as u64);
            blk[at + 6] = name.len() as u8;
            blk[at + 7] = if self.form.kinds { *kind } else { 0 };
            blk[at + 8..at + 8 + name.len()].copy_from_slice(name);
            (last, at) = (at, at + len);
        }
        put16(&mut blk, last + 4, (end - last) as u64);
        if csum {
            put16(&mut blk, bs - 12 + 4, 12);
            blk[bs - 12 + 7] = 0xDE;
        }
        Some(blk)
    }

    /// Makes `blk` the only block of the folder `ino`, with its checksum.
    pub(super) fn store_first_block(&self, sb: &[u8], ino: u64, blk: &[u8]) -> WResult<()> {
        self.set_data(ino, blk)?;
        let raw = self.get_raw(ino)?;
        let dir = self.inode(ino).ok_or(READ_FAILED)?;
        if let Some(&b0) = self.dir_blocks(&dir).ok_or(READ_FAILED)?.first() {
            let mut b = self.block(b0)?;
            self.dir_tail_csum(sb, ino, &raw, &mut b);
            self.put_block(b0, &b)?;
        }
        Ok(())
    }

    /// Gives the folder `dino`, which lies in its inode, a block: a new name goes there.
    pub(super) fn dir_to_block(&self, sb: &[u8], dino: u64) -> WResult<()> {
        let dir = self.inode(dino).ok_or(READ_FAILED)?;
        let entries = dir.inline_entries().ok_or(READ_FAILED)?;
        let parent = le32(&dir.block, 0);
        // (an inode has no more room than a block)
        let blk = self.first_dir_block(self.csum(sb), (dino, parent), &entries).ok_or(READ_FAILED)?;
        self.store_first_block(sb, dino, &blk)
    }

    /// Takes the entry `name` out of the folder `dino`, which lies in its inode; its inode number. Where it is: a
    /// full disk has no block for the folder.
    pub(super) fn inline_remove(&self, dino: u64, name: &str) -> WResult<u64> {
        let mut raw = self.get_raw(dino)?;
        for part in parts(&raw).ok_or(READ_FAILED)? {
            let len = part.len();
            if let Some(ino) = cut_entry(&mut raw[part], len, name.as_bytes()) {
                inline::changed(&mut raw);
                self.put_inode(dino, &mut raw)?;
                return Ok(ino);
            }
        }
        Err(NOT_FOUND)
    }

    /// The folder above the folder `ino`, which lies in its inode, is `parent` now.
    pub(super) fn inline_dotdot(&self, ino: u64, parent: u64) -> WResult<()> {
        let mut raw = self.get_raw(ino)?;
        put32(&mut raw, inline::HEAD_AT, parent);
        self.put_inode(ino, &mut raw)
    }
}
