//! The date of a file goes with it: what is unpacked has the one the archive says, what is copied
//! or moved to another drive the one it had – as on every other system. A date without a time zone
//! (zip, old RAR) is one of the clock here, as the packer writes it (`archive_pack.rs`). An archive
//! may say any date it likes: it is only a number, and one the drive cannot hold leaves today's.

use crate::unrar_wire::Written;
use std::fs::File;
use std::io::Read;
use std::time::{Duration, SystemTime};
use ultar_i18n::{calendar::Date, tz::session_offset};

/// Seconds from 1601, where Windows begins, to 1970.
const WINDOWS: i64 = 11_644_473_600;

/// Gives an open file or folder its date.
pub(super) fn set(open: &File, date: Option<SystemTime>) {
    if let Some(date) = date {
        let _ = open.set_modified(date);
    }
}

/// `seconds` since 1970; nothing before says when a file was written.
fn utc(seconds: i64) -> Option<SystemTime> {
    let since = u64::try_from(seconds).ok().filter(|s| *s > 0)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(since))
}

/// A day and the seconds of its clock here; the first day of 1980 is what packers write that know
/// no date.
fn here((year, month, day): (i32, u8, u8), clock: i64) -> Option<SystemTime> {
    if (year, month, day) == (1980, 1, 1) {
        return None;
    }
    let days = Date::new(year, month, day).ok()?.days_since_unix_epoch();
    by_clock(days * 86_400 + clock)
}

/// `local`: seconds since 1970 by the clock here.
fn by_clock(local: i64) -> Option<SystemTime> {
    // the offset at that moment: first looked up by the clock itself, which is off by it
    let near = local.checked_sub(i64::from(session_offset(local)))?;
    utc(local.checked_sub(i64::from(session_offset(near)))?)
}

/// The date of a zip entry: the one in UTC that most packers add, else the clock's.
pub(super) fn of_zip<R: Read>(entry: &zip::read::ZipFile<'_, R>) -> Option<SystemTime> {
    let named = entry.extra_data_fields().find_map(|field| match field {
        zip::ExtraField::ExtendedTimestamp(t) => t.mod_time().map(i64::from),
        zip::ExtraField::Ntfs(t) => {
            let seconds = i64::try_from(t.mtime() / 10_000_000).ok()?;
            Some(seconds - WINDOWS)
        }
        _ => None,
    });
    if let Some(date) = named.and_then(utc) {
        return Some(date);
    }
    let t = entry.last_modified()?;
    let clock = (i64::from(t.hour()) * 60 + i64::from(t.minute())) * 60 + i64::from(t.second());
    here((t.year().into(), t.month(), t.day()), clock)
}

/// The date of a tar entry.
pub(super) fn of_tar(header: &tar::Header) -> Option<SystemTime> {
    utc(i64::try_from(header.mtime().ok()?).ok()?)
}

/// The date of a 7z entry.
pub(super) fn of_7z(entry: &sevenz_rust2::ArchiveEntry) -> Option<SystemTime> {
    let date = SystemTime::from(entry.last_modified_date());
    let said = entry.has_last_modified_date && date > SystemTime::UNIX_EPOCH;
    said.then_some(date)
}

/// The date of a RAR entry.
pub(super) fn of_rar(written: Written) -> Option<SystemTime> {
    match written {
        Written::Unknown => None,
        Written::At(seconds) => utc(seconds),
        Written::Clock(seconds) => by_clock(seconds),
        Written::Dos(dos) => {
            let part = |from: u32, bits: u32| dos >> from & ((1 << bits) - 1);
            let small = |from, bits| part(from, bits) as u8;
            let day = (1980 + part(25, 7) as i32, small(21, 4), small(16, 5));
            let clock = (part(11, 5) * 60 + part(5, 6)) * 60 + part(0, 5) * 2;
            here(day, i64::from(clock))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(date: Option<SystemTime>) -> Option<u64> {
        let since = date?.duration_since(SystemTime::UNIX_EPOCH);
        since.ok().map(|d| d.as_secs())
    }

    #[test]
    fn a_clock_time_and_a_number_are_the_same_moment() {
        // 2011-03-04 05:06:06, as a zip or an old RAR says it
        let dos = (31 << 9 | 3 << 5 | 4) << 16 | (5 << 11 | 6 << 5 | 3);
        let offset = session_offset(1_299_215_166);
        let there = u64::try_from(1_299_215_166 - i64::from(offset)).unwrap();
        assert_eq!(seconds(of_rar(Written::Dos(dos))), Some(there));
        let clock = Written::Clock(1_299_215_166);
        assert_eq!(seconds(of_rar(clock)), Some(there));
        let named = Written::At(1_299_215_166);
        assert_eq!(seconds(of_rar(named)), Some(1_299_215_166));
    }

    #[test]
    fn what_says_no_date_has_none() {
        // nothing, the first day of a clock that was never set, a day no calendar has
        for written in [
            Written::Unknown,
            Written::At(0),
            Written::At(i64::MIN),
            Written::Clock(i64::MIN),
            Written::Dos(0),
            Written::Dos(1 << 21 | 1 << 16),
            Written::Dos(u32::MAX),
        ] {
            assert_eq!(of_rar(written), None, "{written:?}");
        }
        assert!(of_rar(Written::At(i64::MAX)).is_none_or(|d| d > SystemTime::UNIX_EPOCH));
    }
}
