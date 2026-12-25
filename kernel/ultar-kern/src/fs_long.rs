//! Files that go to a disk or come from it as a whole, piece by piece (`fs_turns.rs`): between two pieces the file
//! systems are free for everybody else.
//!
//! A file up to 256 MiB is held in memory while it is open and stored when it is closed. Stored under one hold of the
//! lock, 200 MiB kept the G1's file systems from everybody for three seconds (24.12.2026), on a USB stick for
//! longer – and a file opened there was read the same way.

use super::fs_turns::{self, PIECE};
use super::{foreign_read, held_read, with_ext4, with_rw, Node, EIO_NODE, MOUNTS};
use crate::ext4::{Layout, NO_SPACE};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};

/// A piece on a removable drive, or on one of another system that is only read here: such a disk is slower.
pub(crate) const SLOW_PIECE: usize = 256 << 10;
const EIO: i64 = 5;
const ENOSPC: i64 = 28;

/// Lets the others at the file systems between two pieces of a long access ([`super::Turns::give_way`]).
pub(crate) fn give_way() {
    MOUNTS.give_way();
}

/// A piece that took longer than this (ns) is followed by one that would have taken so long at most …
const LONG_NS: u64 = 40_000_000;
/// … one that took less than this by a larger one.
const SHORT_NS: u64 = 5_000_000;
/// No piece is made smaller than this.
const LEAST: usize = 64 << 10;
/// The size the pieces of each mount have come to (a power of two): everybody else waits for one of them at most. With
/// pieces of 1 MiB a drive that writes 1.5 MB/s kept all files from everybody for 0.7 s each (OFFEN-PLAN 3.30).
static STEP: [AtomicUsize; 32] = [const { AtomicUsize::new(SLOW_PIECE) }; 32];

/// Moves one piece of mount `i` with `f`, which is given its size: `most` at most, less on a slow drive. (The time it
/// waits for the lock behind somebody else says nothing about the drive.)
pub(crate) fn one_piece<R>(i: usize, most: usize, f: impl FnOnce(usize) -> R) -> R {
    let step = &STEP[i % STEP.len()];
    let size = step.load(Ordering::Relaxed).min(most);
    let (start, waited) = (crate::arch::uptime_ns(), fs_turns::waited());
    let r = f(size);
    let took = (crate::arch::uptime_ns() - start).saturating_sub(fs_turns::waited() - waited);
    if took > LONG_NS {
        let fits = (size as u64 * LONG_NS / took).max(LEAST as u64);
        step.store(1 << fits.ilog2(), Ordering::Relaxed);
    } else if took < SHORT_NS && size < PIECE {
        step.store(size * 2, Ordering::Relaxed);
    }
    r
}

/// Gives `each` the bytes from `at` on of a file on mount `i` in pieces of `piece` bytes at most that end on whole pieces
/// of the file, others going first in between; `false` as soon as `each` says so.
pub(crate) fn pieces(i: usize, at: u64, len: usize, piece: usize, mut each: impl FnMut(u64, core::ops::Range<usize>) -> bool) -> bool {
    let mut done = 0;
    while done < len {
        if done > 0 {
            give_way();
        }
        let pos = at + done as u64;
        let moved = one_piece(i, piece, |size| {
            let n = (size - (pos % size as u64) as usize).min(len - done);
            each(pos, done..done + n).then_some(n)
        });
        let Some(n) = moved else { return false };
        done += n;
    }
    true
}

/// A file whose content is still to be read ([`Long::read`]), without the lock.
pub(super) enum Long {
    Ext4(Layout),
    /// On a removable drive that is written: its size.
    Rw(u64),
    /// On an exFAT or NTFS that is only read: its size.
    Foreign(u64),
}

impl Long {
    /// The file `rel` of mount `i`, read whole; an I/O error when a part of it cannot be read or memory is refused.
    pub(super) fn read(self, i: usize, rel: &str) -> Node {
        let data = match self {
            Long::Ext4(l) => crate::bigfile::read(i, (&l.runs, l.block), 0, l.size.div_ceil(4096) as usize).map(|mut d| {
                d.truncate(l.size as usize);
                d
            }),
            Long::Rw(size) => with_rw(i, |x| x.read_open(rel)).flatten().and_then(|r| slow(i, size, |at, buf| held_read(i, &r, at, buf))),
            Long::Foreign(size) => slow(i, size, |at, buf| foreign_read(i, rel, at, buf)),
        };
        data.map_or(Node::Dev(EIO_NODE), |d| Node::File(Arc::new(d)))
    }
}

/// `size` bytes read from mount `i` with `read` (position, room; the bytes read) in small pieces.
fn slow(i: usize, size: u64, mut read: impl FnMut(u64, &mut [u8]) -> Option<usize>) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_vec(usize::try_from(size).ok()?)?;
    let len = out.len();
    pieces(i, 0, len, SLOW_PIECE, |at, part| read(at, &mut out[part.clone()]) == Some(part.len())).then_some(out)
}

/// Stores `data` as the file `rel` of the ext4 mount `i`, which keeps its old content until all of it is there;
/// with `durable`, whether it is on the medium. `None`: not done here – it is short, somebody took the
/// name away meanwhile, or there is no room beside the old content ([`crate::ext4::Ext4::write_file`] does these).
pub(super) fn store_ext4(i: usize, rel: &str, data: &[u8], durable: bool) -> Option<Result<bool, &'static str>> {
    if data.len() <= 2 * PIECE {
        return None;
    }
    let mut sp = match with_ext4(i, |x| x.spool_begin(rel))? {
        Ok(sp) => sp,
        Err(e) => return Some(Err(e)),
    };
    let mut refused = None;
    let all = pieces(i, 0, data.len(), PIECE, |_, part| match with_ext4(i, |x| x.spool_append(&mut sp, &data[part])) {
        Some(Ok(())) => true,
        other => {
            refused = other.and_then(Result::err);
            false
        }
    });
    give_way();
    with_ext4(i, |x| {
        if !all || !x.spool_named(&sp, rel) {
            x.spool_abort(sp);
            return refused.filter(|e| *e != NO_SPACE).map(Err);
        }
        Some(x.spool_finish(sp, data.len() as u64).map(|()| !durable || x.sync()))
    })?
}

/// Like [`store_ext4`] on a removable drive's FAT or exFAT; its files are on the medium when this returns.
pub(super) fn store_rw(i: usize, rel: &str, data: &[u8]) -> Option<Result<(), i64>> {
    if data.len() <= 2 * SLOW_PIECE {
        return None;
    }
    let id = match with_rw(i, |x| x.grow_begin())? {
        Ok(id) => id,
        Err(e) => return Some(Err(e)),
    };
    let mut done = Ok(());
    pieces(i, 0, data.len(), SLOW_PIECE, |_, part| {
        done = with_rw(i, |x| x.grow(id, &data[part])).unwrap_or(Err(-EIO));
        done.is_ok()
    });
    give_way();
    let done = done.and_then(|()| with_rw(i, |x| x.grow_end(id, rel)).unwrap_or(Err(-EIO)));
    if done.is_err() {
        let _ = with_rw(i, |x| x.grow_drop(id));
    }
    if done == Err(-ENOSPC) { None } else { Some(done) }
}

/// Whether a file of `size` bytes is read piece by piece, `piece` bytes at a time.
pub(super) fn long(size: u64, piece: usize) -> bool {
    size > 2 * piece as u64
}
