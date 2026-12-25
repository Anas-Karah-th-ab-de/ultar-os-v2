//! The times in a directory entry: a file's last change, to 2 s on FAT and to 10 ms on exFAT, and
//! its last access, to the day on FAT and to 2 s on exFAT; both know the years 1980 to 2107.
//!
//! Written in UTC, as the kernel does not know where it is; exFAT says so in the entry. Read in UTC
//! too, on exFAT by the offset that stands beside a time.

use crate::common::{dos_time, flush, le16, le32, put16, put32, write_bytes, Dev, Error, R};
use crate::exfat::ExFat;
use crate::exfat_dir::set_sum;
use crate::fat::Fat;
use alloc::string::String;

/// Nanoseconds since 1970 (negative: before).
pub type Ns = i64;

const SECOND: Ns = 1_000_000_000;
/// The step of the byte beside an exFAT time that counts on from its 2 s.
const STEP: Ns = 10_000_000;
/// 1980-01-01 and the last second of 2107, in seconds since 1970.
const FIRST: i64 = 315_532_800;
const LAST: i64 = 4_354_819_199;
/// An exFAT time is in UTC: the offset is known (the top bit), and it is none.
const UTC: u8 = 0x80;

/// When a file was last read and last changed, as its entry says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// Last read (whoever wrote the drive said so; this writer notes it when it makes the file).
    pub accessed: Ns,
    /// Content last changed.
    pub modified: Ns,
}

/// What a folder holds under one name.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its name.
    pub name: String,
    /// A folder.
    pub dir: bool,
    /// Bytes in the file (0: a folder).
    pub size: u64,
    /// Its times.
    pub times: Times,
}

/// Where the entries of a new name have their times from.
#[derive(Clone, Copy)]
pub(crate) enum When<'a> {
    /// Made now: seconds since 1970.
    Now(u64),
    /// The entry of the name the file had: a file that is moved keeps its times.
    Of(&'a [u8]),
}

/// A DOS date and time in seconds since 1970. A month or day 0 (no clock) is the first.
fn unix_time(date: u16, time: u16) -> i64 {
    let (date, time) = (i64::from(date), i64::from(time));
    let (y, m, d) = (
        1980 + (date >> 9),
        (date >> 5 & 15).max(1),
        (date & 31).max(1),
    );
    // days from civil (H. Hinnant)
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    days * 86_400 + (time >> 11) * 3600 + (time >> 5 & 63) * 60 + (time & 31) * 2
}

/// The nearest time both formats can hold: date and time (to 2 s), and the 10 ms after them.
fn stamp(at: Ns) -> ((u16, u16), u8) {
    let there = at.div_euclid(SECOND);
    let secs = there.clamp(FIRST, LAST);
    let rest = if secs == there {
        at.rem_euclid(SECOND)
    } else {
        0
    };
    let steps = (secs % 2 * SECOND + rest) / STEP;
    (dos_time(secs as u64), steps as u8)
}

/// The times of the FAT entry `e` (32 bytes).
pub(crate) fn of_fat(e: &[u8]) -> Times {
    Times {
        accessed: unix_time(le16(e, 18), 0) * SECOND,
        modified: unix_time(le16(e, 24), le16(e, 22)) * SECOND,
    }
}

/// Puts those that are given into the FAT entry `e`.
pub(crate) fn set_fat(e: &mut [u8], accessed: Option<Ns>, modified: Option<Ns>) {
    if let Some(at) = accessed {
        let ((date, _), _) = stamp(at);
        put16(e, 18, date);
    }
    if let Some(at) = modified {
        let ((date, time), _) = stamp(at);
        put16(e, 22, time);
        put16(e, 24, date);
    }
}

/// Gives the new FAT entry `e` its times: made, last read and last changed.
pub(crate) fn new_fat(e: &mut [u8], when: When) {
    match when {
        When::Now(now) => {
            let (date, time) = dos_time(now);
            put16(e, 14, time);
            put16(e, 16, date);
            let now = now as Ns * SECOND;
            set_fat(e, Some(now), Some(now));
        }
        When::Of(old) => {
            for places in [13..20, 22..26] {
                e[places.clone()].copy_from_slice(&old[places]);
            }
        }
    }
}

/// An exFAT time: the places of the time, of its 10 ms (the last access has none) and its offset.
type At = (usize, Option<usize>, usize);
const MADE: At = (8, Some(20), 22);
const MODIFIED: At = (12, Some(21), 23);
const ACCESSED: At = (16, None, 24);

fn read(e: &[u8], (at, steps, offset): At) -> Ns {
    let t = le32(e, at);
    let mut secs = unix_time((t >> 16) as u16, t as u16);
    if e[offset] & UTC != 0 {
        // quarters of an hour east of UTC, seven bits with a sign
        secs -= i64::from((e[offset] << 1) as i8 >> 1) * 900;
    }
    secs * SECOND + steps.map_or(0, |s| Ns::from(e[s].min(199)) * STEP)
}

fn write(e: &mut [u8], (at, steps, offset): At, ns: Ns) {
    let ((date, time), more) = stamp(ns);
    put32(e, at, u32::from(date) << 16 | u32::from(time));
    if let Some(s) = steps {
        e[s] = more;
    }
    e[offset] = UTC;
}

/// The times of the exFAT file entry `e` (32 bytes).
pub(crate) fn of_exfat(e: &[u8]) -> Times {
    Times {
        accessed: read(e, ACCESSED),
        modified: read(e, MODIFIED),
    }
}

/// Puts those that are given into the exFAT entry set `set`, with its checksum.
pub(crate) fn set_exfat(set: &mut [u8], accessed: Option<Ns>, modified: Option<Ns>) {
    if let Some(at) = accessed {
        write(set, ACCESSED, at);
    }
    if let Some(at) = modified {
        write(set, MODIFIED, at);
    }
    let sum = set_sum(set);
    put16(set, 2, sum);
}

/// Gives the new exFAT entry set `set` its times and its checksum.
pub(crate) fn new_exfat(set: &mut [u8], when: When) {
    match when {
        When::Now(now) => {
            let now = now as Ns * SECOND;
            write(set, MADE, now);
            set_exfat(set, Some(now), Some(now));
        }
        When::Of(old) => {
            set[8..25].copy_from_slice(&old[8..25]);
            set_exfat(set, None, None);
        }
    }
}

impl Fat {
    /// Sets those times of the file or folder at `path` that are given. (One sector is written:
    /// whatever happens, the volume is as whole as before.)
    pub fn set_times(
        &mut self,
        dev: &mut impl Dev,
        path: &str,
        accessed: Option<Ns>,
        modified: Option<Ns>,
    ) -> R<()> {
        let (_, l, e) = self.entry(dev, path)?;
        let slot = e.ok_or(Error::NotFound)?.slot;
        let mut raw = l.raw[slot * 32..slot * 32 + 32].to_vec();
        set_fat(&mut raw, accessed, modified);
        write_bytes(dev, l.at[slot], &raw)?;
        flush(dev)
    }
}

impl ExFat {
    /// See [`Fat::set_times`]: the file entry has the times and the checksum of its set.
    pub fn set_times(
        &mut self,
        dev: &mut impl Dev,
        path: &str,
        accessed: Option<Ns>,
        modified: Option<Ns>,
    ) -> R<()> {
        let (_, l, e) = self.entry(dev, path)?;
        let e = e.ok_or(Error::NotFound)?;
        let mut set = l.raw[e.slot * 32..(e.slot + e.count) * 32].to_vec();
        set_exfat(&mut set, accessed, modified);
        write_bytes(dev, l.at[e.slot], &set[..32])?;
        flush(dev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_comes_back_to_its_step() {
        // 2026-12-25 11:22:33.456789, a leap day, both ends of what the formats know
        for secs in [1_798_197_753, 1_709_208_061, FIRST, LAST] {
            let at = secs * SECOND + 456_789_000;
            let ((date, time), steps) = stamp(at);
            assert_eq!(unix_time(date, time), secs / 2 * 2, "{secs}");
            assert_eq!(i64::from(steps), secs % 2 * 100 + 45, "{secs}");
        }
        // before and after: the nearest one
        assert_eq!(stamp(-5), ((0x21, 0), 0));
        assert_eq!(stamp(i64::MAX), (dos_time(LAST as u64), 100));
        assert_eq!(unix_time(0, 0), FIRST);
        // what no clock says is still a number of those years
        let odd = |date| (FIRST..LAST + 70 * 86_400).contains(&unix_time(date, 0xffff));
        assert!((0..=u16::MAX).all(odd));
    }

    #[test]
    fn the_offset_beside_a_time_counts() {
        let mut e = [0u8; 32];
        write(&mut e, MODIFIED, 1_798_197_753 * SECOND);
        assert_eq!(read(&e, MODIFIED), 1_798_197_753 * SECOND);
        for (offset, east) in [(4u8, 3600), (0x80 - 20, -5 * 3600)] {
            e[23] = UTC | offset;
            let there = read(&e, MODIFIED);
            assert_eq!(there, (1_798_197_753 - east) * SECOND, "{offset}");
        }
        // none is known: taken for UTC
        e[23] = 4;
        assert_eq!(read(&e, MODIFIED), 1_798_197_753 * SECOND);
    }
}
