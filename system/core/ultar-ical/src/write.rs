//! Writing events as an iCalendar file (RFC 5545), for another calendar or another person.
//!
//! A single event is written in universal time, so every program reads it right. A series is
//! written in its own time zone, with the zone's rules beside it (`VTIMEZONE`): only so it stays
//! at its hour when the clocks change.

use crate::zone::Zone;
use crate::{date_of, day_of, later, own_zone, DAY, MORNING};
use chrono::{Datelike, NaiveDate, Weekday};
use icalendar::parser::{Calendar, Component, Parameter, Property};
use ultar_bus::messages::calendar::{Date, Entry};

type Line = Property<'static>;

/// The file with `events`, written by somebody in `here` at `now` (seconds since 1970).
pub fn write(events: &[Entry], here: Zone, now: i64) -> String {
    let mut components: Vec<Part> = Vec::new();
    let mut zones: Vec<(Zone, i32)> = Vec::new();
    for e in events.iter().filter(|e| !e.rule.is_empty() && !e.all_day) {
        let (zone, year) = (own_zone(e, here), i32::from(e.date.year));
        match zones.iter_mut().find(|(z, _)| *z == zone) {
            Some((_, first)) => *first = year.min(*first),
            None => zones.push((zone, year)),
        }
    }
    components.extend(zones.iter().map(|(zone, year)| time_zone(*zone, *year)));
    components.extend(events.iter().filter_map(|e| event(e, here, now)));
    let head = [
        ("VERSION", "2.0"),
        ("PRODID", "-//Ultar//Calendar//EN"),
        ("CALSCALE", "GREGORIAN"),
        ("METHOD", "PUBLISH"),
    ];
    let file = Calendar {
        properties: head.iter().map(|(k, v)| line(k, v)).collect(),
        components,
    };
    file.to_string()
}

fn line(name: &str, value: &str) -> Line {
    Property {
        name: name.to_owned().into(),
        val: value.to_owned().into(),
        params: Vec::new(),
    }
}

/// A line of text, its special characters marked.
fn text(name: &str, value: &str) -> Line {
    let marked = value.replace('\\', "\\\\").replace(';', "\\;");
    line(name, &marked.replace(',', "\\,").replace('\n', "\\n"))
}

fn with(mut line: Line, name: &str, value: &str) -> Line {
    line.params.push(Parameter {
        key: name.to_owned().into(),
        val: Some(value.to_owned().into()),
    });
    line
}

type Part = Component<'static>;

fn component(name: &str, properties: Vec<Line>, components: Vec<Part>) -> Part {
    Component {
        name: name.to_owned().into(),
        properties,
        components,
    }
}

fn day(d: NaiveDate) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

fn wall((d, minute): (NaiveDate, u16)) -> String {
    format!("{}T{:02}{:02}00", day(d), minute / 60, minute % 60)
}

fn utc(unix: i64) -> String {
    format!("{}Z", wall(Zone::UTC.wall(unix)))
}

/// How the times of one event are written.
struct Times {
    all_day: bool,
    /// `None`: universal time.
    zone: Option<Zone>,
    /// The zone the event keeps its times in.
    own: Zone,
}

impl Times {
    fn at(&self, name: &str, d: NaiveDate, minute: u16) -> Line {
        if self.all_day {
            return with(line(name, &day(d)), "VALUE", "DATE");
        }
        match self.zone {
            Some(zone) => with(line(name, &wall((d, minute))), "TZID", zone.name()),
            None => line(name, &utc(self.own.unix(d, minute))),
        }
    }
}

fn event(e: &Entry, here: Zone, now: i64) -> Option<Part> {
    let own = own_zone(e, here);
    let start = day_of(e.date)?;
    let times = Times {
        all_day: e.all_day,
        zone: (!e.rule.is_empty()).then_some(own),
        own,
    };
    let (end, end_minute) = match e.all_day {
        true => (
            later(e.date, (e.duration_minutes / DAY).max(1)).and_then(day_of)?,
            0,
        ),
        false => own.wall(own.unix(start, e.start_minute) + i64::from(e.duration_minutes) * 60),
    };
    let mut lines = vec![
        text("UID", &e.uid),
        line("DTSTAMP", &utc(now)),
        times.at("DTSTART", start, e.start_minute),
        times.at("DTEND", end, end_minute),
        text("SUMMARY", &e.title),
    ];
    for (name, value) in [("LOCATION", &e.place), ("DESCRIPTION", &e.note)] {
        if !value.is_empty() {
            lines.push(text(name, value));
        }
    }
    if !e.rule.is_empty() {
        lines.push(line("RRULE", &rule(e, own)));
        let skipped = e.skipped.iter().filter_map(|d| day_of(*d));
        lines.extend(skipped.map(|d| times.at("EXDATE", d, e.start_minute)));
    }
    Some(component("VEVENT", lines, alarm(e).into_iter().collect()))
}

fn rule(e: &Entry, own: Zone) -> String {
    match e.until.and_then(day_of) {
        None => e.rule.clone(),
        Some(last) if e.all_day => format!("{};UNTIL={}", e.rule, day(last)),
        Some(last) => format!("{};UNTIL={}", e.rule, utc(own.unix(last, e.start_minute))),
    }
}

fn alarm(e: &Entry) -> Option<Part> {
    let base = if e.all_day { MORNING } else { 0 };
    let before = i64::from(e.reminder?) - base;
    let sign = if before > 0 { "-" } else { "" };
    let lines = vec![
        line("ACTION", "DISPLAY"),
        line("TRIGGER", &format!("{sign}PT{}M", before.abs())),
        text("DESCRIPTION", &e.title),
    ];
    Some(component("VALARM", lines, Vec::new()))
}

/// One change of the clock: the instant, seconds east of UTC before and after.
type Change = (i64, i64, i64);

/// The changes of the clock in `zone` in `year`.
fn changes(zone: Zone, year: i32) -> Vec<Change> {
    const STEP: i64 = 86_400;
    let first = NaiveDate::from_ymd_opt(year, 1, 1).map_or(0, |d| Zone::UTC.unix(d, 0));
    let mut out = Vec::new();
    for day in 0..366 {
        let (mut a, mut b) = (first + day * STEP, first + (day + 1) * STEP);
        let (from, to) = (zone.offset(a), zone.offset(b));
        if from == to {
            continue;
        }
        while b - a > 1 {
            let middle = a + (b - a) / 2;
            if zone.offset(middle) == from {
                a = middle;
            } else {
                b = middle;
            }
        }
        out.push((b, from, to));
    }
    out
}

/// `3 -1 Sunday`: the month, which of its weeks (from the end if it is always the last one).
fn place(d: NaiveDate, last: bool) -> (u32, i32, Weekday) {
    let week = if last { -1 } else { (d.day0() / 7) as i32 + 1 };
    (d.month(), week, d.weekday())
}

fn is_last(d: NaiveDate) -> bool {
    d.checked_add_days(chrono::Days::new(7))
        .is_none_or(|n| n.month() != d.month())
}

/// The rules of `zone` from the year before `year` on.
fn time_zone(zone: Zone, year: i32) -> Part {
    let year = year - 1;
    let coming: Vec<Vec<Change>> = (0..12).map(|n| changes(zone, year + n)).collect();
    let mut parts: Vec<Part> = Vec::new();
    for i in 0..coming[0].len() {
        // this change of the year, in this year and the following ones
        let all: Vec<Change> = coming.iter().filter_map(|c| c.get(i).copied()).collect();
        let name = if all[0].2 > all[0].1 {
            "DAYLIGHT"
        } else {
            "STANDARD"
        };
        parts.push(component(name, repeated(&all, coming.len()), Vec::new()));
    }
    if parts.is_empty() {
        let day = NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default();
        let at = zone.offset(Zone::UTC.unix(NaiveDate::from_ymd_opt(year, 7, 1).unwrap_or(day), 0));
        parts.push(component(
            "STANDARD",
            observance(&(0, at, at), (day, 0)),
            Vec::new(),
        ));
    }
    component("VTIMEZONE", vec![line("TZID", zone.name())], parts)
}

/// The first of `all` with a rule for the others, if they come on the same Sunday of the same
/// month in each of `years` years, else with their days.
fn repeated(all: &[Change], years: usize) -> Vec<Line> {
    let on = |c: &Change| Zone::UTC.wall(c.0 + c.1);
    let days: Vec<NaiveDate> = all.iter().map(|c| on(c).0).collect();
    let last = days.iter().all(|d| is_last(*d));
    let mut lines = observance(&all[0], on(&all[0]));
    if days.len() == years && days.iter().all(|d| place(*d, last) == place(days[0], last)) {
        let (month, week, weekday) = place(days[0], last);
        let weekday = weekday.to_string()[..2].to_ascii_uppercase();
        let rule = format!("FREQ=YEARLY;BYMONTH={month};BYDAY={week}{weekday}");
        lines.push(line("RRULE", &rule));
    } else {
        lines.extend(all[1..].iter().map(|c| line("RDATE", &wall(on(c)))));
    }
    lines
}

fn observance(change: &Change, on: (NaiveDate, u16)) -> Vec<Line> {
    vec![
        line("DTSTART", &wall(on)),
        line("TZOFFSETFROM", &offset(change.1)),
        line("TZOFFSETTO", &offset(change.2)),
    ]
}

/// `+0100` for 3600 seconds.
fn offset(seconds: i64) -> String {
    let (sign, s) = (if seconds < 0 { '-' } else { '+' }, seconds.abs());
    let short = format!("{sign}{:02}{:02}", s / 3600, s / 60 % 60);
    if s % 60 == 0 {
        short
    } else {
        format!("{short}{:02}", s % 60)
    }
}

/// A file name for `e`: its title without what a path may not have, and the day.
pub fn file_name(title: &str, date: Date) -> String {
    let kept = |c: char| {
        if c.is_alphanumeric() || " -_".contains(c) {
            c
        } else {
            ' '
        }
    };
    let words: String = title.chars().map(kept).collect();
    let mut name = words.split_whitespace().collect::<Vec<_>>().join(" ");
    while name.len() > 80 {
        name.pop();
    }
    let day = day_of(date).and_then(date_of).map_or(String::new(), |d| {
        format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
    });
    format!("{} {day}.ics", name.trim()).trim_start().to_owned()
}
