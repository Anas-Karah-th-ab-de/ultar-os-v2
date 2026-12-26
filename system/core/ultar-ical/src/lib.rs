//! Calendar arithmetic for the calendar service and the calendar app (OFFEN-PLAN 11.14,
//! 11.23a): what an event may look like ([`check`]), the time zones ([`zone::Zone`]), the
//! repetition rules ([`rule::Rule`], library `rrule`) and when an event takes place in the
//! person's time zone ([`occurrences`]). With the feature `ics` also iCalendar files
//! ([`read`], [`write`], library `icalendar`).
//!
//! An [`Entry`] keeps the wall time of its own zone, so a weekly meeting in New York stays at
//! ten o'clock there, whatever the clocks do here. Only whole-day events and events without a
//! zone are the same everywhere. A rule repeats days, never hours: every occurrence begins at
//! the same wall time.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

#[cfg(feature = "ics")]
mod foreign_zone;
#[cfg(feature = "ics")]
pub mod read;
pub mod rule;
#[cfg(feature = "ics")]
pub mod windows;
#[cfg(feature = "ics")]
pub mod write;
pub mod zone;

use chrono::{Datelike, Days, NaiveDate, TimeDelta};
use rule::Rule;
use ultar_bus::messages::calendar::{
    Date, Entry, MAX_MINUTES, MAX_NOTE, MAX_PLACE, MAX_REMINDER, MAX_SKIPPED, MAX_TITLE, MAX_UID,
};
use zone::Zone;

#[cfg(all(test, feature = "ics"))]
mod ics_tests;

/// Minutes of a day.
pub const DAY: u32 = 1440;
/// The hour whole-day events are reminded at, in minutes.
pub const MORNING: i64 = 9 * 60;
/// The years a calendar covers.
const YEARS: std::ops::RangeInclusive<u16> = 1970..=2200;

/// `date` as a day of the calendar library; `None`: there is no such day (1970–2200).
pub fn day_of(date: Date) -> Option<NaiveDate> {
    let known = YEARS.contains(&date.year);
    let day = NaiveDate::from_ymd_opt(date.year.into(), date.month.into(), date.day.into());
    day.filter(|_| known)
}

/// The day of the calendar library as the bus writes it; `None` outside 1970–2200.
pub fn date_of(day: NaiveDate) -> Option<Date> {
    let year = u16::try_from(day.year())
        .ok()
        .filter(|y| YEARS.contains(y))?;
    Some(Date {
        year,
        month: day.month() as u8,
        day: day.day() as u8,
    })
}

/// The day `days` after `date` (`None` outside 1970–2200).
pub fn later(date: Date, days: u32) -> Option<Date> {
    moved(date, days.into())
}

/// The day `days` after `date`, before it if negative (`None` outside 1970–2200).
pub fn moved(date: Date, days: i64) -> Option<Date> {
    date_of(day_of(date)?.checked_add_signed(TimeDelta::try_days(days)?)?)
}

/// `text` cut to `max` bytes, never inside a letter.
fn clip(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The id of the occurrence of the series `uid` on `day` as an event of its own.
pub fn part_of(uid: &str, day: Date) -> String {
    let tail = format!("#{:04}{:02}{:02}", day.year, day.month, day.day);
    format!("{}{tail}", clip(uid, MAX_UID - tail.len()))
}

/// The series and the day of an id [`part_of`] made; `None`: it is none.
pub fn part(uid: &str) -> Option<(&str, Date)> {
    let (series, day) = uid.rsplit_once('#')?;
    let number = |a: usize, b: usize| day.get(a..b)?.parse::<u16>().ok();
    let date = Date {
        year: number(0, 4)?,
        month: u8::try_from(number(4, 6)?).ok()?,
        day: u8::try_from(number(6, 8)?).ok()?,
    };
    (day.len() == 8 && day_of(date).is_some()).then_some((series, date))
}

/// Whether `text` is one line of at most `max` bytes.
fn line(text: &str, max: usize) -> bool {
    text.len() <= max && !text.chars().any(char::is_control)
}

/// Whether every field of `e` is in range and its rule and zone are known.
pub fn check(e: &Entry) -> bool {
    let note = |c: char| c.is_control() && c != '\n' && c != '\t';
    let whole = !e.all_day || (e.start_minute == 0 && e.duration_minutes.is_multiple_of(DAY));
    let zone = e.zone.is_empty() || (!e.all_day && Zone::named(&e.zone).is_some());
    day_of(e.date).is_some()
        && u32::from(e.start_minute) < DAY
        && e.duration_minutes <= MAX_MINUTES
        && whole
        && zone
        && !e.title.trim().is_empty()
        && line(&e.title, MAX_TITLE)
        && line(&e.place, MAX_PLACE)
        && line(&e.uid, MAX_UID)
        && e.note.len() <= MAX_NOTE
        && !e.note.chars().any(note)
        && e.reminder.is_none_or(|r| r <= MAX_REMINDER)
        && e.skipped.len() <= MAX_SKIPPED
        && e.skipped.iter().all(|d| day_of(*d).is_some())
        && e.until.is_none_or(|d| day_of(d).is_some())
        && (e.rule.is_empty() || Rule::parse(&e.rule, e.date).is_some_and(|r| r.comes()))
}

/// When one occurrence takes place, in the zone asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    /// The day it begins in the event's own zone.
    pub own: Date,
    /// The day it begins.
    pub date: Date,
    /// Start in minutes after midnight.
    pub start_minute: u16,
    /// The start as an instant, in seconds since 1970.
    pub unix: i64,
}

/// The zone `e` keeps its times in, for somebody in `here`.
pub fn own_zone(e: &Entry, here: Zone) -> Zone {
    if e.all_day {
        return here;
    }
    Zone::named(&e.zone).unwrap_or(here)
}

/// The days `e` begins on in its own zone, from `from` to `to`, the days it skips left out.
fn own_days(e: &Entry, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let Some(first) = day_of(e.date) else {
        return Vec::new();
    };
    let last = e.until.and_then(day_of).map_or(to, |until| to.min(until));
    let mut days = if e.rule.is_empty() {
        vec![first]
    } else {
        Rule::parse(&e.rule, e.date).map_or_else(Vec::new, |rule| rule.days(from, last))
    };
    days.retain(|d| (from..=last).contains(d));
    if !e.rule.is_empty() {
        days.retain(|d| !e.skipped.iter().any(|s| day_of(*s) == Some(*d)));
    }
    days
}

/// Every occurrence of `e` that takes place on one of the `days` days from `from` on, for
/// somebody in `here`: what begins there and what began before and still lasts.
pub fn occurrences(e: &Entry, from: Date, days: u32, here: Zone) -> Vec<When> {
    let (Some(first), Some(end)) = (day_of(from), later(from, days).and_then(day_of)) else {
        return Vec::new();
    };
    // a day more on both sides: elsewhere it may be another date
    let back = Days::new(u64::from(e.duration_minutes / DAY) + 2);
    let (Some(a), Some(b)) = (
        first.checked_sub_days(back),
        end.checked_add_days(Days::new(1)),
    ) else {
        return Vec::new();
    };
    let zone = own_zone(e, here);
    let (opens, closes) = (here.unix(first, 0), here.unix(end, 0));
    let mut out = Vec::new();
    for day in own_days(e, a, b) {
        let unix = zone.unix(day, e.start_minute);
        let ends = match e.all_day {
            // whole days end at midnight, also when the clock was changed in between
            true => day
                .checked_add_days(Days::new((e.duration_minutes / DAY).max(1).into()))
                .map_or(unix, |d| zone.unix(d, 0)),
            false => unix + i64::from(e.duration_minutes) * 60,
        };
        let there = unix < closes && (ends > opens || (ends == unix && unix >= opens));
        let (date, start_minute) = here.wall(unix);
        if let (true, Some(own), Some(date)) = (there, date_of(day), date_of(date)) {
            out.push(When {
                own,
                date,
                start_minute,
                unix,
            });
        }
    }
    out
}

/// When the reminder of an occurrence of `e` is due, in seconds since 1970.
pub fn reminder_due(e: &Entry, when: &When) -> Option<i64> {
    let before = i64::from(e.reminder?);
    let base = if e.all_day { MORNING } else { 0 };
    Some(when.unix + (base - before) * 60)
}

#[cfg(test)]
mod tests;
