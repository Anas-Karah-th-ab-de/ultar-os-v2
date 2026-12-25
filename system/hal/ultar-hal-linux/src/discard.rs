//! Telling a drive that all of its blocks may go: the drive's own erase, as far as the kernel
//! offers it for any block device.
//!
//! Overwriting cannot reach the spare blocks of a flash drive (stick, card, SSD). The drive
//! itself can: `BLKSECDISCARD` asks it to erase the blocks for good (SD and eMMC "secure
//! erase/trim"; few USB sticks pass it on), `BLKDISCARD` tells it that the blocks are unused
//! (TRIM/UNMAP – most SSDs then give zeros back and clear the blocks when they tidy up, but
//! that is the drive's promise, not a proof). Both take a byte range.
//!
//! Two ioctls with one argument each: a pointer to two `u64` (start, length) that the kernel
//! only reads and that live on the stack for the call.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, opcode, Opcode, Setter};
use std::fs::File;

const BLKDISCARD: Opcode = opcode::none(0x12, 119);
const BLKSECDISCARD: Opcode = opcode::none(0x12, 125);

/// What the drive did with the request to drop all of its blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discarded {
    /// The drive erased them for good (its secure erase).
    Secure,
    /// The drive took note that they are unused (TRIM/UNMAP).
    Plain,
    /// The drive (or this kind of file) knows neither.
    No,
}

/// Bytes asked for at once: the kernel comes back only when the drive has done them.
const PIECE: u64 = 1 << 30;

/// Asks for the bytes `start..start + len` with one of the two requests.
fn ask(drive: &File, secure: bool, start: u64, len: u64) -> bool {
    let range = [start, len];
    // SAFETY: the argument points to two u64 on this stack frame; the kernel reads them
    // during the call and keeps no pointer.
    let done = unsafe {
        if secure {
            ioctl(drive, Setter::<BLKSECDISCARD, [u64; 2]>::new(range))
        } else {
            ioctl(drive, Setter::<BLKDISCARD, [u64; 2]>::new(range))
        }
    };
    done.is_ok()
}

/// Asks the drive behind `drive` to drop the bytes `0..size`: its secure erase when it has
/// one, a plain discard otherwise. [`Discarded::No`] as well when it gave up on the way.
pub fn discard_all(drive: &File, size: u64) -> Discarded {
    let first = PIECE.min(size);
    let secure = ask(drive, true, 0, first);
    if !secure && !ask(drive, false, 0, first) {
        return Discarded::No;
    }
    let mut at = first;
    while at < size {
        let len = PIECE.min(size - at);
        if !ask(drive, secure, at, len) {
            return Discarded::No;
        }
        at += len;
    }
    if secure {
        Discarded::Secure
    } else {
        Discarded::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_file_knows_no_discard_and_keeps_its_content() {
        let path = std::env::temp_dir().join(format!("hal-discard-{}", std::process::id()));
        std::fs::write(&path, b"content").unwrap();
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        assert_eq!(discard_all(&file, 7), Discarded::No);
        assert_eq!(std::fs::read(&path).unwrap(), b"content");
        std::fs::remove_file(&path).unwrap();
    }
}
