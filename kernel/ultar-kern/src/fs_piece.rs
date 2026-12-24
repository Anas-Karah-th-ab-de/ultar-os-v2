//! A file on a disk that is written piece by piece (`ofile/large.rs`): on a writable ext4 its [`Spool`], on a
//! removable drive's FAT or exFAT the volume's own (`ultar_fatw` `grow.rs`, by number). One set of
//! functions for both, by the number of the mount.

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

/// Opens the existing file `rel` on mount `i`: `EIO` unreadable, `EFBIG` it cannot grow piece by piece.
pub fn open(i: usize, rel: &str) -> Option<Result<Opened, i64>> {
    if let Some(r) = with_ext4(i, |x| x.spool_open(rel).map(|g| (g, x.block_size()))) {
        return Some(match r {
            Ok((g, block)) => Ok(Opened { base: g.size - g.tail.len() as u64, tail: g.tail, piece: Piece::Ext4(g.spool), block }),
            Err(e) if e == crate::msg::EXT4_READ => Err(-EIO),
            Err(_) => Err(-EFBIG),
        });
    }
    let (id, size) = match with_rw(i, |x| x.grow_open(rel))? {
        Ok(o) => o,
        Err(e) => return Some(Err(if e == -EIO { e } else { -EFBIG })),
    };
    Some(Ok(Opened { piece: Piece::Fat(id), base: size, tail: Vec::new(), block: FAT_BLOCK }))
}

/// The next bytes of the file (whole blocks, except for the last piece).
pub fn append(i: usize, p: &mut Piece, data: &[u8]) -> bool {
    match p {
        Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_append(sp, data)), Some(Ok(()))),
        Piece::Fat(id) => matches!(with_rw(i, |x| x.grow(*id, data)), Some(Ok(()))),
    }
}

/// Reads the bytes from `pos` on (all of them inside the file).
pub fn read(i: usize, p: &Piece, pos: u64, out: &mut [u8]) -> bool {
    match p {
        Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_read(sp, pos, out)), Some(Ok(()))),
        Piece::Fat(id) => with_rw(i, |x| x.grow_read(*id, pos, out)).flatten() == Some(out.len()),
    }
}

/// Overwrites the bytes from `pos` on (all of them inside the file).
pub fn overwrite(i: usize, p: &mut Piece, pos: u64, data: &[u8]) -> bool {
    match p {
        Piece::Ext4(sp) => matches!(with_ext4(i, |x| x.spool_overwrite(sp, pos, data)), Some(Ok(()))),
        Piece::Fat(id) => matches!(with_rw(i, |x| x.grow_over(*id, pos, data)), Some(Ok(()))),
    }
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
