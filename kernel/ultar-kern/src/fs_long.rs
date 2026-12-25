//! Files that go to a disk or come from it as a whole, piece by piece (`fs_turns.rs`): between two pieces the file
//! systems are free for everybody else.
//!
//! A file up to 256 MiB is held in memory while it is open and stored when it is closed. Stored under one hold of the
//! lock, 200 MiB kept the G1's file systems from everybody for three seconds (24.12.2026), on a USB stick for
//! longer – and a file opened there was read the same way.

use super::fs_turns::PIECE;
use super::{foreign_read, held_read, with_ext4, with_rw, Node, EIO_NODE, MOUNTS};
use crate::ext4::{Layout, NO_SPACE};
use alloc::sync::Arc;
use alloc::vec::Vec;

/// A piece on a removable drive, or on one of another system that is only read here: such a disk is slower.
pub(crate) const SLOW_PIECE: usize = 256 << 10;
const EIO: i64 = 5;
const ENOSPC: i64 = 28;

/// Lets the others at the file systems between two pieces of a long access ([`super::Turns::give_way`]).
pub(crate) fn give_way() {
    MOUNTS.give_way();
}

/// Gives `each` the bytes from `at` on in pieces that end on whole pieces of the file, others going first in between;
/// `false` as soon as `each` says so.
pub(crate) fn pieces(
    at: u64,
    len: usize,
    piece: usize,
    mut each: impl FnMut(u64, core::ops::Range<usize>) -> bool,
) -> bool {
    let mut done = 0;
    while done < len {
        if done > 0 {
            give_way();
        }
        let pos = at + done as u64;
        let n = (piece - (pos % piece as u64) as usize).min(len - done);
        if !each(pos, done..done + n) {
            return false;
        }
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
            Long::Ext4(l) => {
                crate::bigfile::read(i, (&l.runs, l.block), 0, l.size.div_ceil(4096) as usize).map(
                    |mut d| {
                        d.truncate(l.size as usize);
                        d
                    },
                )
            }
            Long::Rw(size) => with_rw(i, |x| x.read_open(rel))
                .flatten()
                .and_then(|r| slow(size, |at, buf| held_read(i, &r, at, buf))),
            Long::Foreign(size) => slow(size, |at, buf| foreign_read(i, rel, at, buf)),
        };
        data.map_or(Node::Dev(EIO_NODE), |d| Node::File(Arc::new(d)))
    }
}

/// `size` bytes read with `read` (position, room; the bytes read) in small pieces.
fn slow(size: u64, mut read: impl FnMut(u64, &mut [u8]) -> Option<usize>) -> Option<Vec<u8>> {
    let mut out = crate::mem::try_vec(usize::try_from(size).ok()?)?;
    let len = out.len();
    pieces(0, len, SLOW_PIECE, |at, part| {
        read(at, &mut out[part.clone()]) == Some(part.len())
    })
    .then_some(out)
}

/// Stores `data` as the file `rel` of the ext4 mount `i`, which keeps its old content until all of it is there;
/// with `durable`, whether it is on the medium. `None`: not done here – it is short, somebody took the
/// name away meanwhile, or there is no room beside the old content ([`crate::ext4::Ext4::write_file`] does these).
pub(super) fn store_ext4(
    i: usize,
    rel: &str,
    data: &[u8],
    durable: bool,
) -> Option<Result<bool, &'static str>> {
    if data.len() <= 2 * PIECE {
        return None;
    }
    let mut sp = match with_ext4(i, |x| x.spool_begin(rel))? {
        Ok(sp) => sp,
        Err(e) => return Some(Err(e)),
    };
    let mut refused = None;
    let all = pieces(0, data.len(), PIECE, |_, part| {
        match with_ext4(i, |x| x.spool_append(&mut sp, &data[part])) {
            Some(Ok(())) => true,
            other => {
                refused = other.and_then(Result::err);
                false
            }
        }
    });
    give_way();
    with_ext4(i, |x| {
        if !all || !x.spool_named(&sp, rel) {
            x.spool_abort(sp);
            return refused.filter(|e| *e != NO_SPACE).map(Err);
        }
        Some(
            x.spool_finish(sp, data.len() as u64)
                .map(|()| !durable || x.sync()),
        )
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
    pieces(0, data.len(), SLOW_PIECE, |_, part| {
        done = with_rw(i, |x| x.grow(id, &data[part])).unwrap_or(Err(-EIO));
        done.is_ok()
    });
    give_way();
    let done = done.and_then(|()| with_rw(i, |x| x.grow_end(id, rel)).unwrap_or(Err(-EIO)));
    if done.is_err() {
        let _ = with_rw(i, |x| x.grow_drop(id));
    }
    if done == Err(-ENOSPC) {
        None
    } else {
        Some(done)
    }
}

/// Whether a file of `size` bytes is read piece by piece, `piece` bytes at a time.
pub(super) fn long(size: u64, piece: usize) -> bool {
    size > 2 * piece as u64
}
