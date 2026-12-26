//! One name in a folder, and metadata read where it lies. Every step of every path comes here, and a new file many
//! times: a list of the folder first asked for memory twice for each name in it, and unpacking 15 651 files spent
//! 921 s in the kernel (VM on the G1, 25.12.2026).

use super::{le32, map::INLINE, Ext4, Inode, WResult, CACHE, CACHE_RUN_MAX, FORCED_MAX, READ_FAILED};
use alloc::string::String;
use ultar_ext4::{cache::Key, dirent, Extent};

impl Ext4 {
    /// The inode number of the entry `name` in the folder `dir`; `Ok(None)`: there is none (`.` and `..` are no
    /// names, as in [`Ext4::entries`]). An error: the folder could not be read as far as it was looked at.
    ///
    /// An indexed folder is read like every other: its index blocks look like records without a name. So a name is
    /// also found when the index is damaged or of a kind this kernel does not know.
    pub(super) fn find(&self, dir: &Inode, name: &str) -> WResult<Option<u64>> {
        if matches!(name, "." | "..") {
            return Ok(None);
        }
        if let Some(known) = self.name_known(dir.no, name) {
            return Ok(known);
        }
        let found = self.search(dir, name)?;
        self.name_is(dir.no, name, found);
        Ok(found)
    }

    fn search(&self, dir: &Inode, name: &str) -> WResult<Option<u64>> {
        // a name that is no UTF-8 is known to programs as `entries` shows it
        let shown = name.contains(char::REPLACEMENT_CHARACTER);
        let is = |n: &[u8]| n == name.as_bytes() || (shown && String::from_utf8_lossy(n) == name);
        let look = |data: &[u8]| dirent::find_by(data, data.len(), is).map(|f| u64::from(f.ino));
        if u64::from(dir.flags) & INLINE != 0 {
            return Ok(dir.inline_parts().ok_or(READ_FAILED)?.into_iter().find_map(look));
        }
        Ok(self.first_with(dir, look)?.map(|(_, ino)| ino))
    }

    /// The first block of the folder `dir` (not one in its inode) in which `look` finds something: its number on the
    /// disk, and what that is. A change looks here too for the block it needs, and reads only that one from the disk
    /// (a new file beside 10 000 others read all of the folder from there: 8 ms, 25.12.2026).
    pub(super) fn first_with<R>(&self, dir: &Inode, look: impl Fn(&[u8]) -> Option<R>) -> WResult<Option<(u64, R)>> {
        let blocks = dir.size.div_ceil(self.bs);
        for Extent { file_block, disk_block, blocks: len, uninit } in self.mapped(dir).ok_or(READ_FAILED)? {
            let len = if uninit { 0 } else { len.min(blocks.saturating_sub(file_block)) };
            if let Some(found) = self.find_in(disk_block, len, dir.size, &look)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// [`Ext4::first_with`] in the `len` blocks from `start` on of a folder of `size` bytes. Blocks in memory are
    /// looked at there; the others are read a few at once, and kept unless the folder would push out everything else.
    fn find_in<R>(&self, start: u64, len: u64, size: u64, look: impl Fn(&[u8]) -> Option<R>) -> WResult<Option<(u64, R)>> {
        let mut k = 0;
        while k < len {
            if let Some(found) = self.in_memory(start + k, &look) {
                if let Some(found) = found {
                    return Ok(Some((start + k, found)));
                }
                k += 1;
                continue;
            }
            let n = (len - k).min((FORCED_MAX as u64 / self.bs).max(1));
            let read = if size > CACHE_RUN_MAX as u64 { self.read_blocks(start + k, n) } else { self.meta_blocks(start + k, n) };
            let read = read.ok_or(READ_FAILED)?;
            let found = read.chunks_exact(self.bs as usize).zip(start + k..).find_map(|(blk, b)| Some((b, look(blk)?)));
            if found.is_some() {
                return Ok(found);
            }
            k += n;
        }
        Ok(None)
    }

    /// `f` on block `b` when it is in memory: not in its place yet, or in [`CACHE`].
    fn in_memory<R>(&self, b: u64, f: impl Fn(&[u8]) -> R) -> Option<R> {
        let key = Key { dev: self.disk as u64, sector: self.lba(b, 1)?, owner: self.id };
        let newer = self.with_newer(b, &f);
        if newer.is_some() {
            return newer;
        }
        let mut c = CACHE.lock();
        // (what is not there is counted once: by who reads it then)
        if c.contains(key) { c.get(key, f) } else { None }
    }

    /// `f` on the metadata block `b`, without a copy when it is in memory. `None`: it could not be read.
    pub(super) fn with_block<R>(&self, b: u64, f: impl Fn(&[u8]) -> R) -> Option<R> {
        self.in_memory(b, &f).or_else(|| self.meta_blocks(b, 1).map(|data| f(&data)))
    }

    /// The first block of the inode table of group `g`.
    pub(super) fn table_of(&self, g: u64) -> Option<u64> {
        let off = g * self.dsize;
        let (b, o) = (self.geo.desc_block(off / self.bs), (off % self.bs) as usize);
        let table = |d: &[u8]| le32(d, o + 8) | if self.dsize >= 64 { le32(d, o + 0x28) << 32 } else { 0 };
        let known = self.gd_cache.lock().iter().find(|(n, _)| *n == b).map(|(_, d)| table(d));
        known.or_else(|| self.gd_block(b).map(|d| table(&d)))
    }
}
