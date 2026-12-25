//! Files and folders whose bytes lie in their inode (`ultar_ext4::inline`, OFFEN-PLAN 3.9). They are read, and a
//! name is taken out of such a folder, where they are. What gets new content gets blocks, as every other file:
//! this writer makes no such inode, and Linux takes one with blocks everywhere. Before 24.12.2026 only the first 60
//! bytes were read (the rest was zeros), the entries of a folder from the wrong place, and writing ended with `EIO`.

use super::map::INLINE;
use super::{le32, put16, put32, Ext4, Inode, WResult, NOT_FOUND, READ_FAILED};
use alloc::vec::Vec;
use ultar_ext4::{dirent, htree, inline};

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

    /// Where the entries of a folder lie that is in its inode.
    pub(super) fn inline_parts(&self) -> Option<[&[u8]; 2]> {
        Some([&self.block[inline::PARENT..], self.rest.as_deref()?])
    }

    /// The entries of a folder that lies in its inode.
    pub(super) fn inline_entries(&self) -> Option<Vec<Entry>> {
        let mut out = Vec::new();
        self.inline_parts()?.into_iter().for_each(|part| entries(part, &mut out));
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

    /// Makes the folder `ino` in the folder `parent` one block: `.`, `..` and `entries` (more than fit are an error).
    pub(super) fn store_first_block(&self, sb: &[u8], (ino, parent): (u64, u64), entries: &[Entry]) -> WResult<()> {
        let bs = self.bs as usize;
        let end = if self.csum(sb) { bs - 12 } else { bs };
        let own = [(ino, 2, b".".to_vec()), (parent, 2, b"..".to_vec())];
        let kind = |k: u8| if self.form.kinds { k } else { 0 };
        let all: Vec<_> = own.iter().chain(entries).map(|e| (e.0 as u32, kind(e.1), e.2.as_slice())).collect();
        let blk = htree::pack(&all, end, bs).ok_or(READ_FAILED)?;
        self.set_data(ino, &self.with_tail(sb, ino, &self.get_raw(ino)?, blk))
    }

    /// Gives the folder `dino`, which lies in its inode, a block: a new name goes there.
    pub(super) fn dir_to_block(&self, sb: &[u8], dino: u64) -> WResult<()> {
        let dir = self.inode(dino).ok_or(READ_FAILED)?;
        let entries = dir.inline_entries().ok_or(READ_FAILED)?;
        // (an inode has no more room than a block)
        self.store_first_block(sb, (dino, le32(&dir.block, 0)), &entries)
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
