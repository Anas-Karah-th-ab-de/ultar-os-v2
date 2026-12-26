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
//! A file with holes, with blocks that were allocated but never written, or with blocks beyond its end
//! is opened the same way (OFFEN-PLAN 3.9): holes read as zeros, a write into one takes blocks for it –
//! reserved like those at the end, named by the tree when the file is finished. Blocks without content
//! are given back at that moment. A file without extents (ext2, ext3) too: what is called tree here are
//! its blocks of numbers then (`map.rs`). One that was only overwritten keeps its tree.
//!
//! The arithmetic (runs, block boundaries) is `ultar-ext4`, tested on the host.

use super::map::{INLINE, SEALED};
use super::{Ext4, WResult, NOT_DIR, NO_DIR};
use crate::msg::{EXT4_CHANGED, EXT4_NOT_FILE, EXT4_READ, EXT4_SEALED};
use alloc::vec::Vec;
use ultar_ext4::sparse::{is_empty, placed, put_runs, sparse_plan, UNWRITTEN};
use ultar_ext4::{append_plan, map_blocks, new_runs, push_run, span, Plan, Runs, HOLE};

/// A file that is read and written piece by piece: its inode and its block runs in file order.
pub struct Spool {
    ino: u64,
    runs: Vec<(u64, u64)>,
    blocks: u64,
    /// The first `kept` blocks are the content of an existing file: they are never given back.
    kept: u64,
    /// That file as it was opened (`None`: a new one).
    was: Option<Was>,
    /// Its partly filled last block: the next piece starts with that block's bytes and fills
    /// it in place.
    tail: Option<u64>,
    /// New blocks that went into its holes.
    filled: Runs,
    /// Keeps the blocks of that file from others when it is removed meanwhile.
    _hold: Option<super::hold::Hold>,
}

/// An existing file as it was opened. Its blocks, those of its tree among them, are held (`hold.rs`): nobody gets
/// them meanwhile, so a map somebody else wrote since has another root.
struct Was {
    size: u64,
    root: [u8; 60],
    /// Its blocks without content.
    spare: Runs,
}

impl Spool {
    /// The file with inode `ino` and the runs `runs`, `blocks` blocks: none of them an existing file's.
    fn new(ino: u64, runs: Runs, blocks: u64) -> Spool {
        Spool { ino, runs, blocks, kept: 0, was: None, tail: None, filled: Runs::new(), _hold: None }
    }

    /// The blocks taken since the file was opened.
    fn added(&self) -> Runs {
        let mut new = placed(&new_runs(&self.runs, self.kept));
        new.extend_from_slice(&self.filled);
        new
    }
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
        self.op(|| self.spool_begin_now(path))
    }

    fn spool_begin_now(&self, path: &str) -> WResult<Spool> {
        let (parent, name) = Self::split(path);
        if name.is_empty() || name.len() > 255 {
            return Err(crate::msg::EXT4_BAD_NAME);
        }
        let (dino, d) = self.lookup(parent).ok_or(NO_DIR)?;
        if !d.is_dir() {
            return Err(NOT_DIR);
        }
        let ino = match self.entries(&d).ok_or(super::READ_FAILED)?.into_iter().find(|e| e.0 == name).map(|e| e.1) {
            Some(i) => self.may_replace(i)?,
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
        if u64::from(self.inode(ino).ok_or(EXT4_READ)?.flags) & SEALED != 0 {
            return Err(EXT4_SEALED);
        }
        Ok(Spool::new(ino, Runs::new(), 0))
    }

    /// The regular file with inode `ino`: its plan and what it was. One that is encrypted or has verity data is
    /// refused (and one whose bytes lie in its inode: never a large one).
    fn whole(&self, ino: u64) -> WResult<(Plan, Was)> {
        let node = self.inode(ino).ok_or(EXT4_READ)?;
        if node.mode & 0xF000 != 0x8000 {
            return Err(EXT4_NOT_FILE);
        }
        if u64::from(node.flags) & (SEALED | INLINE) != 0 {
            return Err(EXT4_SEALED);
        }
        // blocks beyond its end too: they are given back
        let leaves = self.mapped_to(&node, u64::MAX).ok_or(EXT4_READ)?;
        let (plan, spare) = match append_plan(node.size, self.bs, &leaves) {
            Ok(plan) => (plan, Runs::new()),
            Err(_) => sparse_plan(node.size, self.bs, &leaves).map_err(|_| EXT4_READ)?,
        };
        Ok((plan, Was { size: node.size, root: node.block, spare }))
    }

    /// Opens the existing file at `path` to be read piece by piece and to grow at its end.
    /// Nothing is written until the first [`Ext4::spool_append`].
    pub fn spool_open(&self, path: &str) -> WResult<Grown> {
        let (ino, _) = self.lookup(path).ok_or(NO_DIR)?;
        let (plan, was) = self.whole(ino)?;
        let tree = self.get_raw(ino).ok().and_then(|raw| self.data_and_tree(&raw)).ok_or(EXT4_READ)?.1;
        let tail = match plan.tail_block {
            Some(b) => {
                let mut bytes = self.read_blocks(b, 1).ok_or(EXT4_READ)?;
                bytes.truncate(plan.tail_bytes as usize);
                bytes
            }
            // the last block is a hole: its bytes are written like new ones
            None => alloc::vec![0; plan.tail_bytes as usize],
        };
        let hold = self.hold(placed(&plan.runs).into_iter().chain(tree));
        let size = was.size;
        let spool = Spool { kept: plan.blocks, was: Some(was), tail: plan.tail_block, _hold: Some(hold), ..Spool::new(ino, plan.runs, plan.blocks) };
        Ok(Grown { spool, size, tail })
    }

    /// Whether the existing file of `sp` is still what [`Ext4::spool_open`] found: no other
    /// writer replaced it since (its kept blocks would belong to someone else then).
    fn unchanged(&self, sp: &Spool) -> bool {
        sp.was.as_ref().is_none_or(|was| self.inode(sp.ino).is_some_and(|now| now.size == was.size && now.block == was.root))
    }

    /// Writes the next whole blocks of the file (`data.len()` is a multiple of the block size,
    /// except for the last piece). The first piece of an existing file with a partly filled
    /// last block starts with the bytes of that block.
    pub fn spool_append(&self, sp: &mut Spool, data: &[u8]) -> WResult<()> {
        let head = if sp.tail.is_some() { data.len().min(self.bs as usize) } else { 0 };
        if sp.tail.is_some() && !self.unchanged(sp) {
            return Err(EXT4_CHANGED);
        }
        // new blocks first (reserved in memory, see the module documentation); the old last block
        // is filled only when they are on the disk
        let added = self.write_runs_mode(&data[head..], false)?;
        if let Some(block) = sp.tail {
            let mut first = data[..head].to_vec();
            first.resize(self.bs as usize, 0);
            if let Err(e) = self.put_data(block, &first) {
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

    /// Adds `blocks` blocks at the end that are not written (`fallocate`): they read as zeros and keep their place for
    /// what is written into them, reserved like all new blocks. `false`: nothing was added, zeros have to be written –
    /// the last block is not full, or the file system has no extents (ext2, ext3) and cannot tell such blocks apart.
    pub fn spool_extend(&self, sp: &mut Spool, blocks: u64) -> WResult<bool> {
        if !self.form.extents || sp.tail.is_some() {
            return Ok(false);
        }
        for (start, len) in self.alloc_blocks_mode(blocks, false)? {
            sp.blocks += len;
            push_run(&mut sp.runs, start | UNWRITTEN, len);
        }
        Ok(true)
    }

    /// Overwrites the bytes from `pos` on, all of them inside the pieces written so far (or the existing
    /// file below them), in their blocks. An existing file changes at once, as on Linux: a power cut
    /// leaves old or new bytes per sector. What goes into a hole is part of the file when it is finished.
    pub fn spool_overwrite(&self, sp: &mut Spool, pos: u64, data: &[u8]) -> WResult<()> {
        // its blocks would belong to someone else when another writer replaced the file
        if !self.unchanged(sp) {
            return Err(EXT4_CHANGED);
        }
        // at most 1 MiB of blocks at a time
        let step = (1usize << 20) - (pos % self.bs) as usize;
        let mut done = 0;
        while done < data.len() {
            let n = (data.len() - done).min(if done == 0 { step } else { 1 << 20 });
            self.overwrite_piece(sp, pos + done as u64, &data[done..done + n])?;
            done += n;
        }
        Ok(())
    }

    fn overwrite_piece(&self, sp: &mut Spool, pos: u64, data: &[u8]) -> WResult<()> {
        let Some((first, count, skip)) = span(pos, data.len() as u64, self.bs) else { return Ok(()) };
        let bs = self.bs as usize;
        let mut blocks = crate::mem::try_vec(count as usize * bs).ok_or(EXT4_READ)?;
        // the first and the last block keep their other bytes
        for k in [0, count - 1] {
            let at = map_blocks(&sp.runs, first + k, 1).and_then(|r| r.first().copied()).ok_or(EXT4_READ)?.0;
            if !is_empty(at) {
                blocks[k as usize * bs..][..bs].copy_from_slice(&self.read_blocks(at, 1).ok_or(EXT4_READ)?);
            }
        }
        blocks[skip as usize..skip as usize + data.len()].copy_from_slice(data);
        let mut at = 0;
        for (start, len) in map_blocks(&sp.runs, first, count).ok_or(EXT4_READ)? {
            let n = len as usize * bs;
            if start == HOLE {
                self.fill_hole(sp, first + (at / bs) as u64, &blocks[at..at + n])?;
            } else if is_empty(start) {
                self.fill_place(sp, first + (at / bs) as u64, (start & !UNWRITTEN, len), &blocks[at..at + n])?;
            } else {
                self.put_data(start, &blocks[at..at + n])?;
            }
            at += n;
        }
        Ok(())
    }

    /// Gives the hole from file block `first` on the content `data` (whole blocks). Blocks of zeros stay a
    /// hole: a shared mapping writes back every page it holds, also those that were only read.
    fn fill_hole(&self, sp: &mut Spool, first: u64, data: &[u8]) -> WResult<()> {
        let mut at = first;
        let blocks: Vec<&[u8]> = data.chunks(self.bs as usize).collect();
        let empty = |b: &&[u8]| b.iter().all(|&x| x == 0);
        for same in blocks.chunk_by(|a, b| empty(a) == empty(b)) {
            if !empty(&same[0]) {
                let from = (at - first) as usize * self.bs as usize;
                let new = self.write_runs_mode(&data[from..from + same.len() * self.bs as usize], false)?;
                put_runs(&mut sp.runs, at, &new);
                sp.filled.extend(new);
            }
            at += same.len() as u64;
        }
        Ok(())
    }

    /// The first content for blocks of [`Ext4::spool_extend`]: the run `place`, from file block `first` on. Zeros are
    /// there already.
    fn fill_place(&self, sp: &mut Spool, first: u64, place: (u64, u64), data: &[u8]) -> WResult<()> {
        if data.iter().all(|&b| b == 0) {
            return Ok(());
        }
        self.put_data(place.0, data)?;
        put_runs(&mut sp.runs, first, &[place]);
        Ok(())
    }

    /// Cuts the regular file at `path` to `len` bytes (not more than it has); its blocks beyond go.
    pub fn truncate(&self, path: &str, len: u64) -> WResult<()> {
        let (ino, node) = self.lookup(path).ok_or(NO_DIR)?;
        if len > node.size {
            return Err(EXT4_CHANGED);
        }
        let (plan, was) = self.whole(ino)?;
        // (a last block without a place on the disk is not in the plan and stays a hole)
        let keep = len.div_ceil(self.bs).min(plan.blocks);
        let kept: Vec<(u64, u64)> = map_blocks(&plan.runs, 0, keep).unwrap_or_default();
        self.op(|| {
            let mut raw = self.get_raw(ino)?;
            let old_tree = self.data_and_tree(&raw).ok_or(EXT4_READ)?.1;
            let leaves = self.put_inode_runs(ino, &mut raw, &kept, len)?;
            if let Err(e) = self.put_inode(ino, &mut raw) {
                let _ = self.free_new(&leaves);
                return Err(e);
            }
            // the file is complete: blocks that cannot be given back stay marked used
            let _ = self.free_runs(&placed(&new_runs(&plan.runs, keep)));
            let _ = self.free_runs(&was.spare);
            let _ = self.free_runs(&old_tree);
            Ok(())
        })?;
        // the bytes behind the new end in its last block: zero for whoever maps it
        let last = map_blocks(&kept, len / self.bs, 1).and_then(|r| r.first().copied());
        if !len.is_multiple_of(self.bs) && last.is_some_and(|r| r.0 != HOLE) {
            let mut sp = Spool::new(ino, kept, keep);
            let zeros = alloc::vec![0u8; (self.bs - len % self.bs) as usize];
            self.spool_overwrite(&mut sp, len, &zeros)?;
        }
        Ok(())
    }

    /// Reads `out.len()` bytes from byte `pos` of the pieces written so far (and of the
    /// existing file below them).
    pub fn spool_read(&self, sp: &Spool, pos: u64, out: &mut [u8]) -> WResult<()> {
        let Some((first, count, skip)) = span(pos, out.len() as u64, self.bs) else { return Ok(()) };
        let pieces = map_blocks(&sp.runs, first, count).ok_or(EXT4_READ)?;
        let (mut at, mut skip) = (0usize, skip as usize);
        for (start, len) in pieces {
            if is_empty(start) {
                let take = (len as usize * self.bs as usize - skip).min(out.len() - at);
                out[at..at + take].fill(0);
                at += take;
                skip = 0;
                continue;
            }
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
        if at == out.len() { Ok(()) } else { Err(EXT4_READ) }
    }

    /// Writes the inode of a finished spool: extent tree over all runs, size, block count,
    /// times. Gives the blocks the inode no longer needs (the old content of a replaced file;
    /// only the old tree blocks and the blocks without content of a file that grew).
    fn spool_inode(&self, sp: &Spool, len: u64) -> WResult<Vec<(u64, u64)>> {
        if !self.unchanged(sp) {
            return Err(EXT4_CHANGED);
        }
        let mut raw = self.get_raw(sp.ino)?;
        self.empty_inline(&mut raw)?;
        let added = sp.added();
        let old = match &sp.was {
            // overwritten where it is: the tree stays, only the times change (it was written anew by every `fsync`)
            Some(was) if added.is_empty() && was.size == len && was.spare.is_empty() => {
                super::times::written(&mut raw);
                self.put_inode(sp.ino, &mut raw)?;
                return Ok(Runs::new());
            }
            Some(was) => {
                let mut old = self.data_and_tree(&raw).ok_or(EXT4_READ)?.1;
                old.extend_from_slice(&was.spare);
                old
            }
            None => self.inode_blocks(&raw),
        };
        // the new blocks are taken on the disk now, right before the tree and the inode name them
        self.commit_runs(&added)?;
        let leaves = self.put_inode_runs(sp.ino, &mut raw, &sp.runs, len)?;
        if let Err(e) = self.put_inode(sp.ino, &mut raw) {
            let _ = self.free_new(&leaves);
            return Err(e);
        }
        Ok(old)
    }

    /// Makes the pieces the file's content of `len` bytes: extent tree, inode, then the blocks
    /// the file no longer needs go. On an error the new pieces are given back and the old
    /// content stays.
    pub fn spool_finish(&self, sp: Spool, len: u64) -> WResult<()> {
        let done = self.op(|| {
            let old = self.spool_inode(&sp, len)?;
            // the file is complete: blocks that cannot be given back stay marked used
            let _ = self.free_runs(&old);
            Ok(())
        });
        match done {
            Ok(()) => Ok(()),
            Err(e) => {
                // taken on the disk already (the error came after `commit_runs`; with a journal that is
                // undone with the change) or still only reserved: both given back
                let added = sp.added();
                if !self.journaled() {
                    let _ = self.free_runs(&added);
                }
                self.give_back(&added);
                Err(e)
            }
        }
    }

    /// Whether `path` still names the file `sp` writes: whoever writes one without holding its name asks before
    /// [`Ext4::spool_finish`] (its inode may be another file's by then).
    pub fn spool_named(&self, sp: &Spool, path: &str) -> bool {
        self.lookup(path).is_some_and(|(ino, _)| ino == sp.ino)
    }

    /// Gives the new pieces of an unfinished spool back (never the blocks of an existing file):
    /// they were only reserved in memory, the disk is not written.
    pub fn spool_abort(&self, sp: Spool) {
        let added = sp.added();
        if !added.is_empty() {
            self.give_back(&added);
        }
    }
}
