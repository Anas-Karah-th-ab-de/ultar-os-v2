//! Files beyond what memory holds, on the disk piece by piece (docs/OFFEN-PLAN.md 3.9).
//!
//! A new file ([`Ext4::spool_begin`]): its blocks are allocated and written as the pieces come;
//! the extent tree and the inode are written at the end ([`Ext4::spool_finish`]). Until then the
//! file keeps its old content. The new blocks are held in memory only (`Ext4::reserved`) and
//! marked used on the disk when the file is finished: a stop before that leaves them free
//! (before 11.12.2026 they were marked at once, and a restart in the middle of a large write
//! left them taken without an owner – device report HW-3 I2).
//!
//! An existing file ([`Ext4::spool_open`]) is read through its runs and grows at its end: its
//! blocks stay where they are, new blocks are written first, the tree and the size follow in
//! one inode write. A partly filled last block is filled in place – those bytes lie beyond the
//! size until the inode is written, so a stop in between shows the old file unchanged.
//!
//! The arithmetic (runs, block boundaries) is `ultar-ext4`, tested on the host.

use super::{le32, now_secs, put16, put32, Ext4, WResult, NOT_DIR, NO_DIR};
use crate::msg::{EXT4_CHANGED, EXT4_INLINE, EXT4_NOT_DENSE, EXT4_READ};
use alloc::vec::Vec;
use ultar_ext4::{append_plan, map_blocks, new_runs, push_run, span, Extent};

/// A file that is read and written piece by piece: its inode and its block runs in file order.
pub struct Spool {
    ino: u64,
    runs: Vec<(u64, u64)>,
    blocks: u64,
    /// The first `kept` blocks are the content of an existing file: they are never given back.
    kept: u64,
    /// Size of that existing file when it was opened.
    old_size: u64,
    /// Its partly filled last block: the next piece starts with that block's bytes and fills
    /// it in place.
    tail: Option<u64>,
}

/// An existing file opened to be read and to grow at its end.
pub struct Grown {
    pub spool: Spool,
    pub size: u64,
    /// The bytes of the partly filled last block (empty when the size ends on a block boundary).
    pub tail: Vec<u8>,
}

impl Ext4 {
    /// Starts writing the file at `path` piece by piece (it is created when missing; its old
    /// content stays until [`Ext4::spool_finish`]).
    pub fn spool_begin(&self, path: &str) -> WResult<Spool> {
        let (parent, name) = Self::split(path);
        if name.is_empty() || name.len() > 255 {
            return Err(crate::msg::EXT4_BAD_NAME);
        }
        let (dino, d) = self.lookup(parent).ok_or(NO_DIR)?;
        if !d.is_dir() {
            return Err(NOT_DIR);
        }
        let ino = match self
            .entries(&d)
            .ok_or(super::READ_FAILED)?
            .into_iter()
            .find(|e| e.0 == name)
            .map(|e| e.1)
        {
            Some(i) if self.inode(i).map(|n| n.is_dir()).unwrap_or(false) => {
                return Err("ist ein Verzeichnis")
            }
            Some(i) => i,
            None => {
                self.can_add(dino)?;
                let i = self.new_inode(0o100644, false)?;
                if let Err(e) = self.dir_add(dino, name, i, 1) {
                    let _ = crate::heap::undo(|| self.free_inode(i, false));
                    return Err(e);
                }
                i
            }
        };
        if le32(&self.get_raw(ino)?, 32) & 0x1000_0000 != 0 {
            return Err(EXT4_INLINE);
        }
        Ok(Spool {
            ino,
            runs: Vec::new(),
            blocks: 0,
            kept: 0,
            old_size: 0,
            tail: None,
        })
    }

    /// The runs of the regular file with inode `ino` when it covers exactly its blocks, all of
    /// them written: (size, plan). Files without extents, with inline data, encrypted or with
    /// verity data, with holes or unwritten blocks are refused.
    fn dense(&self, ino: u64) -> WResult<(u64, ultar_ext4::Plan)> {
        let node = self.inode(ino).ok_or(EXT4_READ)?;
        let refused = 0x1000_0000 | 0x10_0000 | 0x800;
        if node.mode & 0xF000 != 0x8000 || node.flags & 0x80000 == 0 || node.flags & refused != 0 {
            return Err(EXT4_NOT_DENSE);
        }
        let mut found = Vec::new();
        self.extents(&node.block, &mut found);
        let leaves: Vec<Extent> = found
            .iter()
            .map(|e| Extent {
                file_block: e.0,
                disk_block: e.1,
                blocks: e.2,
                uninit: e.3,
            })
            .collect();
        let plan = append_plan(node.size, self.bs, &leaves).map_err(|_| EXT4_NOT_DENSE)?;
        Ok((node.size, plan))
    }

    /// Opens the existing file at `path` to be read piece by piece and to grow at its end.
    /// Nothing is written until the first [`Ext4::spool_append`].
    pub fn spool_open(&self, path: &str) -> WResult<Grown> {
        let (ino, _) = self.lookup(path).ok_or(NO_DIR)?;
        let (size, plan) = self.dense(ino)?;
        let tail = match plan.tail_block {
            Some(b) => {
                let mut bytes = self.read_blocks(b, 1).ok_or(EXT4_READ)?;
                bytes.truncate(plan.tail_bytes as usize);
                bytes
            }
            None => Vec::new(),
        };
        Ok(Grown {
            spool: Spool {
                ino,
                runs: plan.runs,
                blocks: plan.blocks,
                kept: plan.blocks,
                old_size: size,
                tail: plan.tail_block,
            },
            size,
            tail,
        })
    }

    /// Whether the existing file of `sp` is still what [`Ext4::spool_open`] found: no other
    /// writer replaced it since (its kept blocks would belong to someone else then).
    fn unchanged(&self, sp: &Spool) -> bool {
        let Ok((size, plan)) = self.dense(sp.ino) else {
            return false;
        };
        let mut kept = Vec::new();
        for (start, len) in map_blocks(&sp.runs, 0, sp.kept).unwrap_or_default() {
            push_run(&mut kept, start, len);
        }
        size == sp.old_size && plan.blocks == sp.kept && plan.runs == kept
    }

    /// Writes the next whole blocks of the file (`data.len()` is a multiple of the block size,
    /// except for the last piece). The first piece of an existing file with a partly filled
    /// last block starts with the bytes of that block.
    pub fn spool_append(&self, sp: &mut Spool, data: &[u8]) -> WResult<()> {
        let head = if sp.tail.is_some() {
            data.len().min(self.bs as usize)
        } else {
            0
        };
        if sp.tail.is_some() && !self.unchanged(sp) {
            return Err(EXT4_CHANGED);
        }
        // new blocks first (reserved in memory, see the module documentation); the old last block
        // is filled only when they are on the disk
        let added = self.write_runs_mode(&data[head..], false)?;
        if let Some(block) = sp.tail {
            let mut first = data[..head].to_vec();
            first.resize(self.bs as usize, 0);
            if let Err(e) = self.put_block(block, &first) {
                self.give_back(&added);
                return Err(e);
            }
            sp.tail = None;
        }
        for (start, len) in added {
            sp.blocks += len;
            push_run(&mut sp.runs, start, len);
        }
        Ok(())
    }

    /// Reads `out.len()` bytes from byte `pos` of the pieces written so far (and of the
    /// existing file below them).
    pub fn spool_read(&self, sp: &Spool, pos: u64, out: &mut [u8]) -> WResult<()> {
        let Some((first, count, skip)) = span(pos, out.len() as u64, self.bs) else {
            return Ok(());
        };
        let pieces = map_blocks(&sp.runs, first, count).ok_or(EXT4_READ)?;
        let (mut at, mut skip) = (0usize, skip as usize);
        for (start, len) in pieces {
            let mut done = 0u64;
            while done < len && at < out.len() {
                // at most 4 MiB per read
                let n = (len - done).min((4 << 20) / self.bs);
                let data = self.read_blocks(start + done, n).ok_or(EXT4_READ)?;
                let part = data.get(skip..).ok_or(EXT4_READ)?;
                let take = part.len().min(out.len() - at);
                out[at..at + take].copy_from_slice(&part[..take]);
                at += take;
                skip = 0;
                done += n;
            }
        }
        if at == out.len() {
            Ok(())
        } else {
            Err(EXT4_READ)
        }
    }

    /// Writes the inode of a finished spool: extent tree over all runs, size, block count,
    /// times. Gives the blocks the inode no longer needs (the old content of a replaced file;
    /// only the old tree blocks of a file that grew).
    fn spool_inode(&self, sp: &Spool, len: u64) -> WResult<Vec<(u64, u64)>> {
        if sp.kept > 0 && !self.unchanged(sp) {
            return Err(EXT4_CHANGED);
        }
        let mut raw = self.get_raw(sp.ino)?;
        let old = if sp.kept > 0 {
            self.data_and_tree(&raw).map(|t| t.1).unwrap_or_default()
        } else {
            self.inode_blocks(&raw)
        };
        // the new blocks are taken on the disk now, right before the tree and the inode name them
        self.commit_runs(&new_runs(&sp.runs, sp.kept))?;
        let (root, leaves) = self.extent_tree(sp.ino, &raw, &sp.runs)?;
        raw[40..100].copy_from_slice(&root);
        let flags = (le32(&raw, 32) | 0x80000) & !0x1000;
        put32(&mut raw, 32, flags);
        put32(&mut raw, 4, len);
        put32(&mut raw, 108, len >> 32);
        let sectors = (sp.blocks + leaves.len() as u64) * self.bs / 512;
        put32(&mut raw, 0x1C, sectors);
        put16(&mut raw, 0x74, sectors >> 32);
        let now = now_secs();
        put32(&mut raw, 0x0C, now);
        put32(&mut raw, 0x10, now);
        if let Err(e) = self.put_inode(sp.ino, &mut raw) {
            let _ = self.free_runs(&leaves);
            return Err(e);
        }
        Ok(old)
    }

    /// Makes the pieces the file's content of `len` bytes: extent tree, inode, then the blocks
    /// the file no longer needs go. On an error the new pieces are given back and the old
    /// content stays.
    pub fn spool_finish(&self, sp: Spool, len: u64) -> WResult<()> {
        match self.spool_inode(&sp, len) {
            Ok(old) => {
                // the file is complete: blocks that cannot be given back stay marked used
                let _ = self.free_runs(&old);
                Ok(())
            }
            Err(e) => {
                // taken on the disk already (the error came after `commit_runs`) or still only
                // reserved: both given back
                let added = new_runs(&sp.runs, sp.kept);
                let _ = self.free_runs(&added);
                self.give_back(&added);
                Err(e)
            }
        }
    }

    /// Gives the new pieces of an unfinished spool back (never the blocks of an existing file):
    /// they were only reserved in memory, the disk is not written.
    pub fn spool_abort(&self, sp: Spool) {
        let added = new_runs(&sp.runs, sp.kept);
        if !added.is_empty() {
            self.give_back(&added);
        }
    }
}
