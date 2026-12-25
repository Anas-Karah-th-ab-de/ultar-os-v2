//! `ioctl(BLKDISCARD)` on a raw node: the drive is told that a range of the partition holds nothing any more
//! (OFFEN-PLAN 9.9d). The drive service asks for it before it writes over an ejected stick or card: a flash drive then
//! clears its spare blocks as well, which nobody can write over.
//!
//! As on Linux: the node must be open for writing, the range lies on whole sectors inside the partition, and a drive
//! without such a command answers `EOPNOTSUPP`. `BLKSECDISCARD` (an erase of single blocks for good, eMMC) is always
//! refused: no drive here has one. The list of the disks is locked for one command of the drive at a time.

use super::{handle, Part, EBADF, EFAULT, EINVAL, EIO};
use crate::driver::BLOCK;

const EOPNOTSUPP: i64 = 95;
const BLKDISCARD: u64 = 0x1277;
const BLKSECDISCARD: u64 = 0x127d;

/// The two `ioctl`s; `None`: another one, or no raw node.
pub fn ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    if !matches!(req, BLKDISCARD | BLKSECDISCARD) {
        return None;
    }
    let node = handle(fd)?;
    if !node.write {
        return Some(-EBADF);
    }
    if req == BLKSECDISCARD {
        return Some(-EOPNOTSUPP);
    }
    let Some(range) = crate::syscall::get(arg, 16) else { return Some(-EFAULT) };
    let word = |at: usize| range[at..at + 8].iter().rev().fold(0u64, |v, b| v << 8 | *b as u64);
    let (start, len, sector) = (word(0), word(8), node.part.sector_size as u64);
    let inside = start.checked_add(len).is_some_and(|end| end <= node.part.bytes());
    if start % sector != 0 || len % sector != 0 || !inside {
        return Some(-EINVAL);
    }
    Some(discard(&node.part, start / sector, len / sector))
}

/// Lets the drive go of `count` sectors of the partition from its sector `first` on.
fn discard(part: &Part, first: u64, count: u64) -> i64 {
    let mut done = 0;
    while done < count {
        let mut disks = BLOCK.lock();
        let Some(dev) = disks.get_mut(part.disk).filter(|d| !d.gone()) else { return -EIO };
        let n = dev.discards().min(count - done);
        if n == 0 {
            return -EOPNOTSUPP;
        }
        // (as for a raw write: what lies above is read again)
        crate::ext4::cache_clear();
        if let Err(why) = crate::diskstat::discard(dev.as_mut(), part.disk, part.first + first + done, n) {
            crate::kprintln!("[raw] {}: discard refused: {why}", dev.name());
            return if done == 0 { -EOPNOTSUPP } else { -EIO };
        }
        done += n;
        drop(disks);
        BLOCK.give_way(); // (a large drive takes thousands of them)
    }
    0
}
