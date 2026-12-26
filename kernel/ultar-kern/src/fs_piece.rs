//! A file on a disk that is written piece by piece (`ofile/large.rs`): on a writable ext4 its [`Spool`], on a
//! removable drive's FAT or exFAT the volume's own (`ultar_fatw` `grow.rs`, by number). One set of
//! functions for both, by the number of the mount.

use super::fs_long::{pieces, SLOW_PIECE};
use super::fs_turns::PIECE;
use super::{ext4_target, rw_target, tmpfs, with_ext4, with_rw};
use crate::ext4::Spool;
use alloc::string::String;
use alloc::vec::Vec;

/// See the module.
pub enum Piece {
    Ext4(Spool),
    Fat(u32),
}

/// An existing file opened to grow: the piece, the bytes on the disk and those of its last block that are
/// to be written again (ext4), the size of a block.
pub struct Opened {
    pub piece: Piece,
    pub base: u64,
    pub tail: Vec<u8>,
    pub block: u64,
}

const EIO: i64 = 5;
const EFBIG: i64 = 27;
/// Pieces for a FAT are whole multiples of this (any size would do).
const FAT_BLOCK: u64 = 4096;

/// The disk that holds `path` when files on it can be written piece by piece: mount and path inside it.
pub fn target(path: &str) -> Option<(usize, String)> {
    ext4_target(path).or_else(|| rw_target(path))
}

/// Starts the file at host path `path`: the mount, the piece and the block size.
pub fn begin(path: &str) -> Option<(usize, Piece, u64)> {
    let begun = if let Some((i, rel)) = ext4_target(path) {
        let (sp, block) = with_ext4(i, |x| x.spool_begin(&rel).map(|s| (s, x.block_size())))?.ok()?;
        (i, Piece::Ext4(sp), block)
    } else {
        let (i, _) = rw_target(path)?;
        (i, Piece::Fat(with_rw(i, |x| x.grow_begin())?.ok()?), FAT_BLOCK)
    };
    tmpfs::discard(path);
    Some(begun)
}

/// Opens the existing file `rel` on mount `i`: `EIO` unreadable, `EPERM` encrypted or sealed, `EFBIG` it cannot
/// grow piece by piece (a FAT).
pub fn open(i: usize, rel: &str) -> Option<Result<Opened, i64>> {
    if let Some(r) = with_ext4(i, |x| x.spool_open(rel).map(|g| (g, x.block_size()))) {
        return Some(match r {
            Ok((g, block)) => Ok(Opened { base: g.size - g.tail.len() as u64, tail: g.tail, piece: Piece::Ext4(g.spool), block }),
            Err(e) => Err(super::ext4_errno(e)),
        });
    }
    let (id, size) = match with_rw(i, |x| x.grow_open(rel))? {
        Ok(o) => o,
        Err(e) => return Some(Err(if e == -EIO { e } else { -EFBIG })),
    };
    Some(Ok(Opened { piece: Piece::Fat(id), base: size, tail: Vec::new(), block: FAT_BLOCK }))
}

impl Piece {
    /// Bytes moved under one hold of the file systems' lock (`fs_turns.rs`).
    fn step(&self) -> usize {
        match self {
            Piece::Ext4(_) => PIECE,
            Piece::Fat(_) => SLOW_PIECE,
        }
    }
}

/// The next bytes of the file (whole blocks, except for the last piece); how many of them are on their way: all
/// but those from the first piece on that was refused.
pub fn append(i: usize, p: &mut Piece, data: &[u8]) -> usize {
    let mut done = 0;
    pieces(i, 0, data.len(), p.step(), |_, part| {
        let end = part.end;
        let ok = match p {
            Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_append(sp, &data[part])), Some(Ok(()))),
            Piece::Fat(id) => matches!(with_rw(i, |x| x.grow(*id, &data[part])), Some(Ok(()))),
        };
        if ok {
            done = end;
        }
        ok
    });
    done
}

/// Blocks that get their place under one hold of the file systems' lock ([`place`]): 4 GiB.
const PLACES: u64 = 1 << 20;

/// Up to `n` bytes of zeros at the end get their blocks without being written; how many (whole blocks of `block` bytes).
/// Where the disk cannot do that it is nothing: they have to be written.
pub fn place(i: usize, p: &mut Piece, n: u64, block: u64) -> u64 {
    let Piece::Ext4(sp) = p else { return 0 };
    let mut left = n / block;
    while left > 0 {
        let blocks = left.min(PLACES);
        if !matches!(with_ext4(i, |x| x.spool_extend(sp, blocks)), Some(Ok(true))) {
            break;
        }
        left -= blocks;
    }
    (n / block - left) * block
}

/// Reads the bytes from `pos` on (all of them inside the file).
pub fn read(i: usize, p: &Piece, pos: u64, out: &mut [u8]) -> bool {
    pieces(i, pos, out.len(), p.step(), |at, part| match p {
        Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_read(sp, at, &mut out[part])), Some(Ok(()))),
        Piece::Fat(id) => with_rw(i, |x| x.grow_read(*id, at, &mut out[part.clone()])).flatten() == Some(part.len()),
    })
}

/// Overwrites the bytes from `pos` on (all of them inside the file).
pub fn overwrite(i: usize, p: &mut Piece, pos: u64, data: &[u8]) -> bool {
    pieces(i, pos, data.len(), p.step(), |at, part| match p {
        Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_overwrite(sp, at, &data[part])), Some(Ok(()))),
        Piece::Fat(id) => matches!(with_rw(i, |x| x.grow_over(*id, at, &data[part])), Some(Ok(()))),
    })
}

/// Cuts a file on a FAT to `len` bytes; `None`: an ext4 (`Ext4::truncate`).
pub fn cut(i: usize, p: &Piece, len: u64) -> Option<bool> {
    match p {
        Piece::Ext4(_) => None,
        Piece::Fat(id) => Some(matches!(with_rw(i, |x| x.grow_cut(*id, len)), Some(Ok(())))),
    }
}

/// The pieces become the file at host path `path`, `len` bytes, on the medium.
pub fn finish(i: usize, p: Piece, path: &str, len: u64) -> bool {
    match p {
        Piece::Ext4(sp) => with_ext4(i, |x| x.spool_finish(sp, len).is_ok() && x.sync()).unwrap_or(false),
        Piece::Fat(id) => {
            let named = rw_target(path).filter(|t| t.0 == i).is_some_and(|(_, rel)| matches!(with_rw(i, |x| x.grow_end(id, &rel)), Some(Ok(()))));
            if !named {
                drop_piece(i, Piece::Fat(id));
            }
            named
        }
    }
}

/// A file that was not finished: its new blocks are given back.
pub fn drop_piece(i: usize, p: Piece) {
    match p {
        Piece::Ext4(sp) => {
            with_ext4(i, |x| x.spool_abort(sp));
        }
        Piece::Fat(id) => {
            let _ = with_rw(i, |x| x.grow_drop(id));
        }
    }
}

/// Free bytes on mount `i`.
pub fn room(i: usize) -> Option<u64> {
    with_ext4(i, |x| x.space().map(|s| s.0.saturating_mul(s.2))).unwrap_or_else(|| {
        with_rw(i, |x| {
            let (size, _, free) = x.space();
            size.saturating_mul(free)
        })
    })
}
