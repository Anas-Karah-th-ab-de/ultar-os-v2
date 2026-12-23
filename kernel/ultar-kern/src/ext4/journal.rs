//! Changes of a mounted ext4 as transactions in its journal (docs/OFFEN-PLAN.md 7.35 (a)): after a
//! power cut the file system is as before or after each change, never in between. Before, a change
//! wrote its blocks one after the other to their places, and a cut between two of them left blocks
//! taken without an owner that nothing on the device ever gave back.
//!
//! * [`Ext4::op`] runs one change. The metadata blocks it writes stay in memory (`Txn`); data goes
//!   straight to blocks nothing names yet. An error drops the whole change.
//! * Changes that ended wait together (`Log::open`) until something asks for them on the medium
//!   ([`Ext4::sync`]: every `fsync`, every file that is closed), for a second at most, or until they are
//!   many. Then they are one transaction ([`Ext4::commit`]): blocks into the journal, flush, commit
//!   block. A cut leaves all of them or none – never a later one without an earlier one. (A flush per
//!   change made the small file with `fsync` pay for its name, its mode and its bytes one by one,
//!   7.35 (b).)
//! * The blocks go to their places later, many changes at once ([`Ext4::checkpoint`]); until then
//!   every read looks at them in memory first ([`Ext4::overlay`]).
//! * Blocks a change gave back are not used again before that change is durable ([`Log::held`]): a
//!   cut would bring the old owner back, with the new owner's data in it. One whose old content may
//!   still be written to its place waits for the next checkpoint (so no revoke records are needed).
//! * After a moment without changes the journal is emptied and the file system marked clean
//!   ([`Ext4::idle`]): a kernel from before the journal (the other slot) and `e2fsck -n` then see
//!   everything in its place.
//!
//! The layout is Linux's (JBD2, `ultar_ext4::journal`): Linux and e2fsck replay this journal, and
//! this kernel replays theirs ([`Ext4::open_rw`]). A file system without a journal is written as
//! before.

use super::{crc32c, le16, le32, put32, wr, Ext4, WResult, READ_FAILED};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use ultar_ext4::journal::{replay, Format, Super, SUPER_BYTES};

const WRITE_FAILED: &str = "Schreibfehler";
/// `s_feature_incompat`: the journal holds changes that are not in their places.
const RECOVER: u64 = 4;
/// Most bytes of blocks waiting in memory for their places.
const WAITING_MAX: usize = 4 << 20;
/// Most runs of blocks given back that wait (a search for free blocks walks them).
const HELD_MAX: usize = 4096;
/// Most blocks of a journal that is used (Linux makes at most 1 GiB): on a prepared stick every block of it
/// may be the same one, read again and again.
const JOURNAL_MAX: u64 = 1 << 18;
/// Without a change for this long the journal is emptied.
const IDLE_MS: u64 = 2000;
/// Changes that nothing asked for wait at most about this long.
const OPEN_MS: u64 = 1000;
/// Most bytes of blocks of changes that wait to be written together.
const OPEN_MAX: usize = 1 << 20;
/// Bytes written at once.
const PIECE: usize = 1 << 20;

/// A change that is being made.
#[derive(Default)]
struct Txn {
    depth: u32,
    blocks: BTreeMap<u64, Vec<u8>>,
    freed: Vec<(u64, u64)>,
}

/// The journal of a mounted file system.
pub(super) struct Log {
    /// Where its blocks lie on the disk: runs in order.
    runs: Vec<(u64, u64)>,
    /// Its superblock, raw and read.
    raw: Vec<u8>,
    sup: Super,
    format: Format,
    /// The file system is marked "journal in use" on the disk.
    armed: bool,
    /// Writing the journal failed: no change is made any more.
    broken: bool,
    /// Next journal block to write, and how many are in use.
    head: u32,
    used: u32,
    /// Committed blocks that are not in their places yet.
    waiting: BTreeMap<u64, Vec<u8>>,
    /// Blocks given back by changes that are not durable yet, and those that wait for a checkpoint.
    freed: Vec<(u64, u64)>,
    freed_waiting: Vec<(u64, u64)>,
    txn: Option<Txn>,
    /// The changes that ended and are not in the journal yet, and since when.
    open: Txn,
    open_ms: u64,
    last_ms: u64,
}

impl Log {
    /// Runs of blocks that are free but must not be used yet.
    fn held(&self) -> impl Iterator<Item = &(u64, u64)> {
        self.freed.iter().chain(&self.freed_waiting).chain(self.txn.iter().flat_map(|t| &t.freed)).chain(&self.open.freed)
    }

    /// The change being made ended well (or a part of it that is whole): it joins those that wait.
    fn join(&mut self, t: Txn) {
        if self.open.blocks.is_empty() {
            self.open_ms = crate::arch::uptime_ms();
        }
        self.open.blocks.extend(t.blocks);
        self.open.freed.extend(t.freed);
    }

    /// Journal blocks for transactions.
    fn room(&self) -> u32 {
        self.sup.maxlen - self.sup.first
    }

    /// The disk runs of `n` journal blocks from `at` on, round the end of the journal.
    fn place(&self, at: u32, n: u32) -> Option<Vec<(u64, u64)>> {
        let first = n.min(self.sup.maxlen - at);
        let mut out = ultar_ext4::map_blocks(&self.runs, u64::from(at), u64::from(first))?;
        if n > first {
            out.extend(ultar_ext4::map_blocks(&self.runs, u64::from(self.sup.first), u64::from(n - first))?);
        }
        Some(out)
    }
}

impl Ext4 {
    /// Makes the file system writable: what its journal holds goes to its places, then its journal
    /// is used for every change. `false`: it must not be written (an unknown layout, a journal that
    /// cannot be replayed). A file system without a journal is written as it always was.
    pub fn open_rw(&self) -> bool {
        match self.load_journal() {
            Ok(log) => {
                *self.log.lock() = log;
                self.writable()
            }
            Err(e) => {
                crate::kprintln!("[ext4] {}", crate::msg::ext4_journal_refused(self.disk, e));
                false
            }
        }
    }

    fn load_journal(&self) -> WResult<Option<Log>> {
        let sb = self.sb().ok_or(READ_FAILED)?;
        let recover = le32(&sb, 96) & RECOVER != 0;
        let none = |why| if recover { Err(why) } else { Ok(None) };
        // no journal, or one on another device
        if le32(&sb, 92) & 4 == 0 || le32(&sb, 0xE0) == 0 {
            return none("journal missing");
        }
        // checksums of a kind this writer does not know: nothing is written at all
        if le32(&sb, 100) & 0x10 != 0 && !self.csum(&sb) {
            return none("group checksums");
        }
        let Some(runs) = self.journal_runs(le32(&sb, 0xE0)) else { return none("journal inode") };
        let blocks: u64 = runs.iter().map(|r| r.1).sum();
        if blocks > JOURNAL_MAX {
            return none("journal size");
        }
        let raw = self.read_blocks(runs[0].0, 1).ok_or(READ_FAILED)?;
        let Some(mut sup) = Super::parse(&raw, self.bs, blocks).filter(|s| s.checksum_ok(&raw, crc32c)) else { return none("journal superblock") };
        let mut raw = raw;
        raw.truncate(SUPER_BYTES);
        if recover {
            self.replay_journal(&mut sup, &mut raw, &runs)?;
        } else if sup.start != 0 {
            // in use without the mark: not this journal's state any more (as Linux, it is emptied);
            // the numbers go on after the ones that stand in it
            let mut read = |at: u32| self.read_blocks(ultar_ext4::map_blocks(&runs, u64::from(at), 1)?.first()?.0, 1);
            sup.sequence = replay(&sup, crc32c, &mut read, &mut |_, _| Some(())).map_err(|_| "journal damaged")?.0.wrapping_add(1);
            sup.start = 0;
        }
        // smaller than Linux's smallest journal: a change might not fit
        if sup.maxlen - sup.first < 512 {
            return Ok(None);
        }
        sup.incompat = Super::features(self.csum(&sb), self.dsize >= 64);
        let format = sup.format(crc32c);
        let head = sup.first;
        Ok(Some(Log { runs, raw, sup, format, armed: false, broken: false, head, used: 0, waiting: BTreeMap::new(), freed: Vec::new(), freed_waiting: Vec::new(), txn: None, open: Txn::default(), open_ms: 0, last_ms: 0 }))
    }

    /// The disk runs of the journal inode, in order and without holes.
    fn journal_runs(&self, ino: u64) -> Option<Vec<(u64, u64)>> {
        let node = self.inode(ino)?;
        if node.flags & 0x80000 == 0 || node.flags & 0x1000_0000 != 0 || node.mode & 0xF000 != 0x8000 {
            return None;
        }
        let mut found = Vec::new();
        self.extents(&node.block, &mut found);
        let (mut runs, mut next) = (Vec::new(), 0u64);
        for (at, disk, len, _) in found {
            if at != next || self.lba(disk, len).is_none() {
                return None;
            }
            next += len;
            runs.push((disk, len));
        }
        // the inode's size bounds the journal, not blocks past it
        (next > 0 && next * self.bs <= node.size).then_some(runs)
    }

    /// Replays the journal and marks it and the file system clean.
    fn replay_journal(&self, sup: &mut Super, raw: &mut [u8], runs: &[(u64, u64)]) -> WResult<()> {
        let mut read = |at: u32| {
            let place = ultar_ext4::map_blocks(runs, u64::from(at), 1)?;
            self.read_blocks(place.first()?.0, 1)
        };
        let mut write = |b: u64, data: &[u8]| wr(self.disk, self.lba(b, 1)?, data);
        let (sequence, written) = replay(sup, crc32c, &mut read, &mut write).map_err(|_| "journal damaged")?;
        self.gd_cache.lock().clear();
        self.flush_disk()?;
        sup.start = 0;
        sup.sequence = sequence.wrapping_add(1);
        sup.store(raw, crc32c);
        wr(self.disk, self.lba(runs[0].0, 1).ok_or(READ_FAILED)?, raw).ok_or(WRITE_FAILED)?;
        self.flush_disk()?;
        self.mark_recover(false)?;
        self.flush_disk()?;
        crate::kprintln!("[ext4] {}", crate::msg::ext4_journal_replayed(self.disk, written));
        // (a file system that was being resized: what is known of it here is the old layout)
        if Ext4::probe(self.disk, self.part).is_none_or(|now| now.blocks != self.blocks || now.geo != self.geo) {
            return Err("layout changed, usable after the next start");
        }
        Ok(())
    }

    fn flush_disk(&self) -> WResult<()> {
        crate::driver::flush_dev(&mut crate::driver::BLOCK.lock(), self.disk).map_err(|_| WRITE_FAILED)
    }

    /// Sets or clears the superblock's mark "journal in use" on the disk (one sector, `write_sb`).
    fn mark_recover(&self, on: bool) -> WResult<()> {
        let mut sb = super::rd(self.disk, self.part + 2, 1024).ok_or(READ_FAILED)?;
        self.set_recover(&mut sb, on);
        wr(self.disk, self.part + 2, &sb).ok_or(WRITE_FAILED)
    }

    fn set_recover(&self, sb: &mut [u8], on: bool) {
        let bits = le32(sb, 96);
        put32(sb, 96, if on { bits | RECOVER } else { bits & !RECOVER });
        self.seal_sb(sb);
    }

    /// Whether the journal is in use (the mark on the disk is this kernel's own).
    pub(super) fn journaling(&self) -> bool {
        self.log.lock().as_ref().is_some_and(|l| l.armed && !l.broken)
    }

    /// The first disk block of the journal in use (for the tests on the host).
    #[allow(dead_code)] // only `tools/fuzz/kern` calls it
    pub fn journal_places(&self) -> u64 {
        self.log.lock().as_ref().map_or(0, |l| l.runs[0].0)
    }

    /// Whether changes go through a journal.
    pub(super) fn journaled(&self) -> bool {
        self.log.lock().as_ref().is_some_and(|l| l.armed || !crate::bootslot::unconfirmed())
    }

    // ------------------------------------------------------------ reading

    /// Puts the blocks that are not in their places yet over `out`, the content of the blocks from
    /// `b` on as read from the disk.
    pub(super) fn overlay(&self, b: u64, out: &mut [u8]) {
        let log = self.log.lock();
        let Some(l) = log.as_ref() else { return };
        let bs = self.bs as usize;
        let end = b + (out.len() / bs) as u64;
        for map in [Some(&l.waiting), Some(&l.open.blocks), l.txn.as_ref().map(|t| &t.blocks)].into_iter().flatten() {
            for (at, data) in map.range(b..end) {
                out[(at - b) as usize * bs..][..bs].copy_from_slice(data);
            }
        }
    }

    /// Block `b` when it is not in its place yet.
    pub(super) fn newer(&self, b: u64) -> Option<Vec<u8>> {
        let log = self.log.lock();
        let l = log.as_ref()?;
        let data = l.txn.as_ref().and_then(|t| t.blocks.get(&b)).or_else(|| l.open.blocks.get(&b)).or_else(|| l.waiting.get(&b))?;
        let mut out = crate::mem::try_vec(data.len())?;
        out.copy_from_slice(data);
        Some(out)
    }

    /// Runs inside blocks `start..start + len` (relative to `start`) that are free but wait.
    pub(super) fn held_in(&self, start: u64, len: u64) -> Vec<(u64, u64)> {
        let end = start + len;
        let log = self.log.lock();
        let Some(l) = log.as_ref() else { return Vec::new() };
        l.held().filter(|r| r.0 < end && r.0 + r.1 > start).map(|r| (r.0.max(start) - start, (r.0 + r.1).min(end) - r.0.max(start))).collect()
    }

    /// Before `n` blocks are taken from `free` ones: when they are only there with the blocks that
    /// wait, those of the changes before this one are made usable (everything goes to its place).
    pub(super) fn make_room(&self, n: u64, free: u64) {
        let held: u64 = self.log.lock().as_ref().map_or(0, |l| l.held().map(|r| r.1).sum());
        if held > 0 && free < n.saturating_add(held).saturating_add(self.reserved_total()) {
            let _ = self.commit().and_then(|()| self.checkpoint());
        }
    }

    // ------------------------------------------------------------ writing

    /// One change of the file system: all of `f`'s metadata writes happen, or none (its error).
    /// Inside another one it is part of that.
    pub fn op<R>(&self, f: impl FnOnce() -> WResult<R>) -> WResult<R> {
        {
            let mut log = self.log.lock();
            match log.as_mut() {
                None => {
                    drop(log);
                    return f();
                }
                Some(l) if l.broken => return Err(WRITE_FAILED),
                // a system on trial: the slot before it may have to take over, and its kernel does not
                // know the journal (it would not write to a file system marked "in use")
                Some(l) if !l.armed && l.txn.is_none() && crate::bootslot::unconfirmed() => {
                    drop(log);
                    return f();
                }
                Some(l) => crate::heap::kernel(|| l.txn.get_or_insert_with(Txn::default).depth += 1),
            }
        }
        let r = f();
        let mut log = self.log.lock();
        let Some(l) = log.as_mut() else { return r };
        let depth = l.txn.as_mut().map_or(0, |t| {
            t.depth -= 1;
            t.depth
        });
        if depth > 0 {
            return r;
        }
        let t = l.txn.take().unwrap_or_default();
        if r.is_err() {
            drop(log);
            // descriptors the change had written are in the cache only
            self.gd_cache.lock().clear();
            return r;
        }
        if t.blocks.is_empty() {
            return r;
        }
        // all that waits must fit into the journal in one piece
        let room = l.room() / 4;
        let first = !l.open.blocks.is_empty() && l.format.blocks_for(l.open.blocks.len() + t.blocks.len()) >= room;
        if first {
            drop(log);
            self.commit()?;
            log = self.log.lock();
        }
        let Some(l) = log.as_mut() else { return r };
        crate::heap::kernel(|| l.join(t));
        l.last_ms = crate::arch::uptime_ms();
        let full = l.open.blocks.len() * self.bs as usize > OPEN_MAX || l.open.freed.len() > HELD_MAX / 2 || l.format.blocks_for(l.open.blocks.len()) >= room || l.last_ms.saturating_sub(l.open_ms) > OPEN_MS * 4;
        drop(log);
        if full {
            self.commit()?;
        }
        r
    }

    /// Whether a change is being made (its metadata stays in memory).
    pub(super) fn in_op(&self) -> bool {
        self.log.lock().as_ref().is_some_and(|l| l.txn.is_some())
    }

    /// Metadata `data` (whole blocks) for the blocks from `b` on: part of the change being made.
    /// `Ok(false)`: no journal, the caller writes it to its place.
    pub(super) fn journal_put(&self, b: u64, data: &[u8]) -> WResult<bool> {
        if !self.in_op() {
            return Ok(false);
        }
        for (k, part) in data.chunks(self.bs as usize).enumerate() {
            let copy = crate::heap::kernel(|| {
                let mut v = crate::mem::try_vec(self.bs as usize)?;
                v[..part.len()].copy_from_slice(part);
                Some(v)
            });
            let copy = copy.ok_or(READ_FAILED)?;
            let mut log = self.log.lock();
            if let Some(t) = log.as_mut().and_then(|l| l.txn.as_mut()) {
                crate::heap::kernel(|| t.blocks.insert(b + k as u64, copy));
            }
        }
        Ok(true)
    }

    /// Data for the blocks from `b` on. Nothing on the disk names them yet (or they are the file's
    /// own, overwritten): written at once – except blocks whose content waits in memory.
    pub(super) fn put_data(&self, b: u64, data: &[u8]) -> WResult<()> {
        let n = (data.len() as u64).div_ceil(self.bs);
        let waits = self.log.lock().as_ref().is_some_and(|l| {
            l.waiting.range(b..b + n).next().is_some() || l.open.blocks.range(b..b + n).next().is_some() || l.txn.as_ref().is_some_and(|t| t.blocks.range(b..b + n).next().is_some())
        });
        if waits {
            return if self.in_op() { self.put_block(b, data) } else { self.op(|| self.put_block(b, data)) };
        }
        wr(self.disk, self.lba(b, n).ok_or(WRITE_FAILED)?, data).ok_or(WRITE_FAILED)
    }

    /// The runs were given back in the change being made.
    pub(super) fn note_freed(&self, runs: &[(u64, u64)]) {
        if let Some(t) = self.log.lock().as_mut().and_then(|l| l.txn.as_mut()) {
            crate::heap::kernel(|| t.freed.extend_from_slice(runs));
        }
    }

    /// A point of a very large change (a file over thousands of block groups) where the file system
    /// is whole: when the change outgrows a quarter of the journal, its first part is committed. A
    /// cut between the parts leaves blocks taken without an owner, as every cut did before.
    pub(super) fn step(&self) -> WResult<()> {
        let part = {
            let mut log = self.log.lock();
            let Some(l) = log.as_mut() else { return Ok(()) };
            let least = l.room() / 4;
            let Some(t) = l.txn.as_mut() else { return Ok(()) };
            if l.format.blocks_for(t.blocks.len()) < least {
                return Ok(());
            }
            let depth = t.depth;
            core::mem::replace(t, Txn { depth, ..Txn::default() })
        };
        // those that wait first: together with this part they might not fit
        self.commit()?;
        if let Some(l) = self.log.lock().as_mut() {
            crate::heap::kernel(|| l.join(part));
        }
        self.commit()
    }

    /// Writes the changes that wait ([`Log::open`]) to the journal: blocks, flush, commit block. The
    /// change being made, if any, is not touched.
    fn commit(&self) -> WResult<()> {
        // never half done for want of memory
        let done = crate::heap::kernel(|| crate::heap::undo(|| self.commit_now()));
        if done.is_err() {
            if let Some(l) = self.log.lock().as_mut() {
                l.txn = None;
                l.open = Txn::default();
                l.broken = true;
            }
            self.gd_cache.lock().clear();
            crate::kprintln!("[ext4] {}", crate::msg::ext4_journal_broken(self.disk));
        }
        done
    }

    fn commit_now(&self) -> WResult<()> {
        let Some((need, room, used, armed)) = self.log.lock().as_ref().filter(|l| !l.open.blocks.is_empty()).map(|l| {
            (l.format.blocks_for(l.open.blocks.len()), l.room(), l.used, l.armed)
        }) else {
            return Ok(());
        };
        if need >= room {
            return Err(WRITE_FAILED);
        }
        // one block stays free: an empty and a full journal must differ
        if used + need >= room {
            self.checkpoint()?;
        }
        if !armed {
            self.arm()?;
        }
        let (body, commit, body_at, commit_at) = {
            let mut log = self.log.lock();
            let l = log.as_mut().ok_or(WRITE_FAILED)?;
            let (sbb, sbo) = self.sb_place();
            let t = &mut l.open;
            // the copy of the superblock carries the mark too: it goes to its place while the journal
            // is in use
            if let Some(b) = t.blocks.get_mut(&sbb) {
                self.set_recover(&mut b[sbo..sbo + 1024], true);
            }
            let list: Vec<(u64, &[u8])> = t.blocks.iter().map(|(b, d)| (*b, d.as_slice())).collect();
            // the commit block's place is emptied with the body: only its first sector is written later,
            // so a cut leaves it there or not, never half beside what stood there before
            let mut body = l.format.body(l.sup.sequence, &list);
            body.resize(need as usize * self.bs as usize, 0);
            let commit = l.format.commit(l.sup.sequence, super::now_secs());
            let body_at = l.place(l.head, need).ok_or(WRITE_FAILED)?;
            let commit_at = l.place(l.sup.after(l.head, need - 1), 1).ok_or(WRITE_FAILED)?;
            (body, commit, body_at, commit_at[0].0)
        };
        self.write_runs_at(&body_at, &body)?;
        // body and data first; this also makes the changes before this one durable
        self.flush_disk()?;
        self.durable();
        wr(self.disk, self.lba(commit_at, 1).ok_or(WRITE_FAILED)?, &commit[..512]).ok_or(WRITE_FAILED)?;
        let full = {
            let mut log = self.log.lock();
            let l = log.as_mut().ok_or(WRITE_FAILED)?;
            let t = core::mem::take(&mut l.open);
            l.head = l.sup.after(l.head, need);
            l.used += need;
            l.sup.sequence = l.sup.sequence.wrapping_add(1);
            l.waiting.extend(t.blocks);
            for (start, len) in t.freed {
                if l.waiting.range(start..start.saturating_add(len)).next().is_some() {
                    l.freed_waiting.push((start, len));
                } else {
                    l.freed.push((start, len));
                }
            }
            l.used > l.room() / 4 * 3 || l.waiting.len() * self.bs as usize > WAITING_MAX || l.freed.len() + l.freed_waiting.len() > HELD_MAX
        };
        if full {
            self.checkpoint()?;
        }
        Ok(())
    }

    fn write_runs_at(&self, runs: &[(u64, u64)], data: &[u8]) -> WResult<()> {
        let mut at = 0;
        for &(start, len) in runs {
            let bytes = &data[at..at + (len * self.bs) as usize];
            for (k, part) in bytes.chunks(PIECE).enumerate() {
                let b = start + (k * PIECE) as u64 / self.bs;
                wr(self.disk, self.lba(b, part.len() as u64 / self.bs).ok_or(WRITE_FAILED)?, part).ok_or(WRITE_FAILED)?;
            }
            at += bytes.len();
        }
        Ok(())
    }

    /// Every change so far is on the medium: the blocks it gave back may be used.
    fn durable(&self) {
        let lowest = {
            let mut log = self.log.lock();
            let Some(l) = log.as_mut() else { return };
            let lowest = l.freed.iter().map(|r| r.0).min();
            l.freed = Vec::new();
            lowest
        };
        if let Some(b) = lowest {
            self.alloc_from.fetch_min(b, core::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The journal in use from now on: first the mark in the superblock, then the journal's start
    /// (the flush of the first commit makes both durable before the commit block).
    fn arm(&self) -> WResult<()> {
        self.mark_recover(true)?;
        self.flush_disk()?;
        self.store_start(true)?;
        if let Some(l) = self.log.lock().as_mut() {
            l.armed = true;
        }
        Ok(())
    }

    /// Writes the journal's superblock: in use from `head` on, or empty.
    fn store_start(&self, used: bool) -> WResult<()> {
        let (raw, at) = {
            let mut log = self.log.lock();
            let l = log.as_mut().ok_or(WRITE_FAILED)?;
            l.sup.start = if used { l.head } else { 0 };
            let sup = l.sup.clone();
            sup.store(&mut l.raw, crc32c);
            (l.raw.clone(), l.runs[0].0)
        };
        wr(self.disk, self.lba(at, 1).ok_or(WRITE_FAILED)?, &raw).ok_or(WRITE_FAILED)
    }

    /// Brings every committed block to its place; the journal is empty afterwards.
    pub(super) fn checkpoint(&self) -> WResult<()> {
        if self.log.lock().as_ref().is_none_or(|l| l.used == 0) {
            return Ok(());
        }
        // the commit blocks before any block they stand for
        self.flush_disk()?;
        let waiting = self.log.lock().as_mut().map(|l| core::mem::take(&mut l.waiting)).unwrap_or_default();
        let written = self.write_home(&waiting);
        // (still read from memory until the places are durable, and kept when writing failed)
        if let Some(l) = self.log.lock().as_mut() {
            l.waiting = waiting;
        }
        written?;
        self.flush_disk()?;
        self.store_start(true)?;
        self.flush_disk()?;
        self.durable();
        let (gone, lowest) = {
            let mut log = self.log.lock();
            let l = log.as_mut().ok_or(WRITE_FAILED)?;
            l.used = 0;
            let lowest = l.freed_waiting.iter().map(|r| r.0).min();
            l.freed_waiting = Vec::new();
            (core::mem::take(&mut l.waiting), lowest)
        };
        drop(gone);
        if let Some(b) = lowest {
            self.alloc_from.fetch_min(b, core::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }

    /// Writes `blocks` to their places, neighbours in one request.
    fn write_home(&self, blocks: &BTreeMap<u64, Vec<u8>>) -> WResult<()> {
        let mut run: Vec<u8> = Vec::new();
        let mut from = 0u64;
        let write = |from: u64, run: &[u8]| {
            let n = run.len() as u64 / self.bs;
            wr(self.disk, self.lba(from, n).ok_or(WRITE_FAILED)?, run).ok_or(WRITE_FAILED)
        };
        for (b, data) in blocks {
            if !run.is_empty() && (from + run.len() as u64 / self.bs != *b || run.len() >= PIECE) {
                write(from, &run)?;
                run.clear();
            }
            if run.is_empty() {
                from = *b;
            }
            run.extend_from_slice(data);
        }
        if run.is_empty() { Ok(()) } else { write(from, &run) }
    }

    /// Every change so far is on the medium when this returns `true` (`fsync`, `sync`).
    pub fn sync(&self) -> bool {
        if self.log.lock().as_ref().is_some_and(|l| l.broken) || self.commit().is_err() || self.flush_disk().is_err() {
            return false;
        }
        self.durable();
        true
    }

    /// Everything in its place, the journal empty, the file system marked clean (before the machine
    /// goes down, before a drive is taken out).
    pub fn settle(&self) -> bool {
        if self.log.lock().is_some() && self.commit().is_err() {
            return false;
        }
        if !self.journaling() {
            return self.sync();
        }
        let done = crate::heap::kernel(|| {
            crate::heap::undo(|| {
                self.checkpoint()?;
                self.store_start(false)?;
                self.flush_disk()?;
                self.mark_recover(false)?;
                self.flush_disk()
            })
        });
        if let Some(l) = self.log.lock().as_mut() {
            l.armed = false;
            l.broken |= done.is_err();
        }
        done.is_ok()
    }

    /// From the kernel's polling path: [`Ext4::settle`] when nothing changed for a moment, else changes
    /// that have waited for a while go to the medium.
    pub fn idle(&self, now_ms: u64) {
        let (quiet, old) = self.log.lock().as_ref().filter(|l| !l.broken && l.txn.is_none()).map_or((false, false), |l| {
            let waits = !l.open.blocks.is_empty();
            ((l.armed || waits) && now_ms.saturating_sub(l.last_ms) > IDLE_MS, waits && now_ms.saturating_sub(l.open_ms) > OPEN_MS)
        });
        if quiet {
            self.settle();
        } else if old {
            self.sync();
        }
    }

    /// Block of the file system that holds its superblock, and where in it.
    pub(super) fn sb_place(&self) -> (u64, usize) {
        (1024 / self.bs, (1024 % self.bs) as usize)
    }

    /// Renews the checksum of the superblock `sb` after a change in its first half. The checksum
    /// itself lies in the second half, in another sector: four unused bytes of the first half
    /// (`s_snapshot_id`, of a feature that never came) take the change, so the checksum stays and a
    /// power cut never leaves half of a change (PROD-1 N-2).
    pub(super) fn seal_sb(&self, sb: &mut [u8]) {
        if self.csum(sb) {
            let want = le32(sb, 0x3FC) as u32;
            let four = ultar_ext4::journal::keep_crc(&sb[..0x3FC], 0x184, want, crc32c);
            sb[0x184..0x188].copy_from_slice(&four);
        }
        debug_assert_eq!(le16(sb, 56), 0xEF53);
    }
}
