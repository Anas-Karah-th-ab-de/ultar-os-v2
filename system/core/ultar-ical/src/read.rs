//! Reading an iCalendar file (RFC 5545; an invitation, the export of another calendar): what
//! takes place there, as [`Entry`]s. Runs in the calendar app's cell; the file is foreign data.
//!
//! The lines are read by the library `icalendar`; a line that is none is left out instead of
//! making the whole file unreadable. An event that says something this calendar cannot keep
//! (a rule within a day, no start) is counted, never guessed at. A changed occurrence of a
//! series becomes an event of its own, called `<uid>#<day>`, and the series skips that day.
//!
//! The rules of a file may cost only so much work ([`Patience`]): some take the library long to
//! find a day, and a file has room for tens of thousands.

use crate::rule::{Rule, LOST};
use crate::zone::Zone;
use crate::{check, clip, date_of, day_of, foreign_zone::Zones, part_of, MORNING};
use chrono::{Days, NaiveDate};
use icalendar::parser::{unfold, Component, Property};
use std::cell::Cell;
use ultar_bus::messages::calendar::{
    Date, Entry, MAX_EVENTS, MAX_NOTE, MAX_PLACE, MAX_REMINDER, MAX_TITLE, MAX_UID,
};

/// Largest file read.
pub const MAX_FILE: usize = 4 << 20;
/// Deepest nesting of components (calendar, event, alarm; one more for others' extensions).
const DEPTH: usize = 4;
/// Steps the library may go over the rules of one file: about a second.
const STEPS: u64 = 8 * LOST;
/// A rule that counts over more steps than this becomes one with a last day: the calendar counts
/// anew each time it is looked at.
const FAR: u64 = 400;

/// What the rules of a file may still cost, in steps of the library.
pub(crate) struct Patience(Cell<u64>);

impl Patience {
    /// Takes `steps` away; `false`: nothing is left.
    pub(crate) fn spend(&self, steps: u64) -> bool {
        self.0.set(self.0.get().saturating_sub(steps));
        self.0.get() > 0
    }

    /// Whether `rule` names a day in the coming years. When nothing is left, none does.
    pub(crate) fn comes(&self, rule: &Rule) -> bool {
        let comes = self.0.get() > 0 && rule.comes();
        if !comes {
            self.spend(LOST);
        }
        comes
    }
}

/// What a file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    /// What takes place.
    pub events: Vec<Entry>,
    /// The ids of events the sender called off.
    pub cancelled: Vec<String>,
    /// Who invites (name or address, of the first event that names one).
    pub from: String,
    /// How many events could not be taken.
    pub refused: usize,
}

/// Reads the file `data` for somebody in `here`; an event without a title is called
/// `untitled`. `None`: too large, or no calendar at all.
pub fn read(data: &[u8], here: Zone, untitled: &str) -> Option<Found> {
    read_for(STEPS, data, here, untitled)
}

/// [`read`] where the rules may cost `steps`.
pub(crate) fn read_for(steps: u64, data: &[u8], here: Zone, untitled: &str) -> Option<Found> {
    if data.len() > MAX_FILE {
        return None;
    }
    let text = String::from_utf8_lossy(data);
    let text = unfold(text.trim_start_matches('\u{feff}'));
    let calendars = components(&text)?;
    let mut found = Found::default();
    let patience = Patience(Cell::new(steps));
    for calendar in &calendars {
        let off = is(calendar, "METHOD", "CANCEL");
        let zones = Zones::of(calendar, here, &patience);
        for c in calendar.components.iter().filter(|c| c.name == "VEVENT") {
            if found.events.len() >= MAX_EVENTS {
                found.refused += 1;
                continue;
            }
            take(&mut found, c, (&zones, &patience), (off, untitled));
        }
    }
    Some(found)
}

fn prop<'a>(c: &'a Component<'_>, name: &str) -> Option<&'a Property<'a>> {
    c.properties
        .iter()
        .find(|p| p.name.as_str().eq_ignore_ascii_case(name))
}

fn is(c: &Component<'_>, name: &str, value: &str) -> bool {
    prop(c, name).is_some_and(|p| p.val.as_str().trim().eq_ignore_ascii_case(value))
}

/// The value of the parameter `name` of `p`, without its quotation marks.
pub(crate) fn param<'a>(p: &'a Property<'_>, name: &str) -> Option<&'a str> {
    let found = p
        .params
        .iter()
        .find(|x| x.key.as_str().eq_ignore_ascii_case(name));
    found?.val.as_ref().map(|v| v.as_str().trim_matches('"'))
}

/// The calendars of the file; `None` when there is none or something is nested too deep.
fn components(text: &str) -> Option<Vec<Component<'_>>> {
    let (mut done, mut open) = (Vec::new(), Vec::<Component<'_>>::new());
    for line in text.lines() {
        let line = line.trim_end();
        let (key, name) = line.split_once(':').unwrap_or((line, ""));
        if key.eq_ignore_ascii_case("BEGIN") {
            if open.len() == DEPTH {
                return None;
            }
            open.push(Component {
                name: name.trim().to_ascii_uppercase().into(),
                properties: Vec::new(),
                components: Vec::new(),
            });
        } else if key.eq_ignore_ascii_case("END") {
            let Some(closed) = open.pop() else {
                continue;
            };
            match open.last_mut() {
                Some(parent) => parent.components.push(closed),
                None if closed.name == "VCALENDAR" => done.push(closed),
                None => {}
            }
        } else if let (Some(c), Ok(p)) = (open.last_mut(), Property::try_from(line)) {
            c.properties.push(p);
        }
    }
    (!done.is_empty()).then_some(done)
}

/// Takes the event `c` into `found`. `off`: the whole file calls its events off.
fn take(
    found: &mut Found,
    c: &Component<'_>,
    (zones, patience): (&Zones, &Patience),
    (off, untitled): (bool, &str),
) {
    if found.from.is_empty() {
        found.from = prop(c, "ORGANIZER").map(organizer).unwrap_or_default();
    }
    let Some(mut e) = event(c, zones, untitled) else {
        found.refused += 1;
        return;
    };
    // one occurrence of a series: an event of its own, the series skips that day
    if let Some(day) = prop(c, "RECURRENCE-ID").and_then(|p| own_day(&e, p, zones)) {
        let series = found
            .events
            .iter_mut()
            .find(|s| s.uid == e.uid && !s.rule.is_empty());
        if let Some(series) = series.filter(|s| !s.skipped.contains(&day)) {
            series.skipped.push(day);
        }
        e.uid = part_of(&e.uid, day);
        e.rule.clear();
    }
    if off || is(c, "STATUS", "CANCELLED") {
        found.cancelled.push(e.uid);
        return;
    }
    if !settled(&mut e, patience) || !check(&e) {
        found.refused += 1;
        return;
    }
    let extra = more_days(c, &e, zones);
    found.events.push(e.clone());
    for day in extra {
        found.events.push(Entry {
            uid: part_of(&e.uid, day),
            date: day,
            rule: String::new(),
            skipped: Vec::new(),
            ..e.clone()
        });
    }
}

/// Whether the rule of `e` can be kept; one that counts far gets a last day instead.
fn settled(e: &mut Entry, patience: &Patience) -> bool {
    if e.rule.is_empty() {
        return true;
    }
    let rule = Rule::parse(&e.rule, e.date).filter(|r| patience.comes(r));
    let Some(rule) = rule else {
        return false;
    };
    if let Some((last, steps)) = rule.last() {
        patience.spend(steps);
        if steps > FAR {
            let parts = e.rule.split(';').filter(|p| !p.starts_with("COUNT="));
            e.rule = parts.collect::<Vec<_>>().join(";");
            e.until = e.until.into_iter().chain(date_of(last)).min();
        }
    }
    true
}

fn organizer(p: &Property<'_>) -> String {
    let address = p.val.as_str();
    let address = match address.get(..7) {
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto:") => &address[7..],
        _ => address,
    };
    one_line(
        param(p, "CN").filter(|n| !n.is_empty()).unwrap_or(address),
        MAX_TITLE,
    )
}

/// `text` as one line of at most `max` bytes.
fn one_line(text: &str, max: usize) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c.is_control());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    clip(&words.join(" "), max).to_owned()
}

/// `text` with its lines, without other control characters.
fn lines(text: &str, max: usize) -> String {
    let text = text.replace("\r\n", "\n");
    let kept: String = text
        .chars()
        .filter(|c| !c.is_control() || "\n\t".contains(*c))
        .collect();
    clip(kept.trim(), max).to_owned()
}

/// A point in time as a file writes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stamp {
    pub(crate) day: NaiveDate,
    /// Minutes after midnight; `None`: the whole day.
    pub(crate) minute: Option<u16>,
    /// `None`: the wall time wherever one is.
    pub(crate) zone: Option<Zone>,
}

impl Stamp {
    /// `20260105`, `20260105T100000` or `20260105T100000Z`; without `Z` in `zone`.
    pub(crate) fn parse(text: &str, zone: Option<Zone>) -> Option<Stamp> {
        let text = text.trim();
        let digits = |t: &str| {
            let all = t.bytes().all(|b| b.is_ascii_digit());
            t.parse::<u32>().ok().filter(|_| all)
        };
        let part = |a: usize, b: usize| text.get(a..b).and_then(digits);
        let day = NaiveDate::from_ymd_opt(part(0, 4)? as i32, part(4, 6)?, part(6, 8)?)?;
        date_of(day)?;
        let minute = match text.get(8..9) {
            None => None,
            Some("T" | "t") => {
                let (hour, minute) = (part(9, 11)?, part(11, 13)?);
                (hour < 24 && minute < 60).then_some(())?;
                Some((hour * 60 + minute) as u16)
            }
            Some(_) => return None,
        };
        let utc = text.ends_with(['Z', 'z']);
        Some(Stamp {
            day,
            minute,
            zone: if utc { Some(Zone::UTC) } else { zone },
        })
    }

    /// The instant, for a wall time without a zone in `here`.
    pub(crate) fn unix(self, here: Zone) -> i64 {
        self.zone
            .unwrap_or(here)
            .unix(self.day, self.minute.unwrap_or(0))
    }
}

fn stamp(p: &Property<'_>, zones: &Zones) -> Option<Stamp> {
    Stamp::parse(
        p.val.as_str(),
        param(p, "TZID").map(|name| zones.zone(name)),
    )
}

/// Signed minutes of a duration (`-PT15M`, `P1DT2H`, `P2W`).
fn duration(text: &str) -> Option<i64> {
    let text = text.trim();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mut minutes, mut number, mut time) = (0i64, None::<i64>, false);
    for c in rest.strip_prefix('P')?.chars() {
        if let Some(digit) = c.to_digit(10) {
            let so_far = number.unwrap_or(0).checked_mul(10)?;
            number = Some(so_far.checked_add(digit.into())?);
            continue;
        }
        if c == 'T' {
            time = true;
            continue;
        }
        let one = match (c, time) {
            ('W', false) => 7 * 1440,
            ('D', false) => 1440,
            ('H', true) => 60,
            ('M', true) => 1,
            ('S', true) => 0,
            _ => return None,
        };
        minutes = minutes.checked_add(number.take()?.checked_mul(one)?)?;
    }
    number.is_none().then_some(sign * minutes)
}

fn event(c: &Component<'_>, zones: &Zones, untitled: &str) -> Option<Entry> {
    let text = |name: &str| prop(c, name).map_or("", |p| p.val.as_str());
    let start = stamp(prop(c, "DTSTART")?, zones)?;
    let title = one_line(text("SUMMARY"), MAX_TITLE);
    let mut e = Entry {
        uid: one_line(text("UID"), MAX_UID),
        title: if title.is_empty() {
            untitled.to_owned()
        } else {
            title
        },
        date: date_of(start.day)?,
        start_minute: start.minute.unwrap_or(0),
        duration_minutes: u32::try_from(length(c, start, zones)?).ok()?,
        all_day: start.minute.is_none(),
        zone: start.zone.map_or("", Zone::name).to_owned(),
        place: one_line(text("LOCATION"), MAX_PLACE),
        note: lines(text("DESCRIPTION"), MAX_NOTE),
        ..Entry::default()
    };
    if e.all_day {
        e.zone.clear();
    }
    rule(c, &mut e, zones)?;
    for p in c
        .properties
        .iter()
        .filter(|p| p.name.as_str().eq_ignore_ascii_case("EXDATE"))
    {
        e.skipped.extend(own_days(&e, p, zones));
    }
    e.skipped.sort();
    e.skipped.dedup();
    e.reminder = reminder(c, &e, start, zones);
    Some(e)
}

/// How long the event lasts, in minutes.
fn length(c: &Component<'_>, start: Stamp, zones: &Zones) -> Option<i64> {
    if let Some(text) = prop(c, "DURATION") {
        return duration(text.val.as_str()).filter(|m| *m >= 0);
    }
    let whole = start.minute.is_none();
    let Some(end) = prop(c, "DTEND").and_then(|p| stamp(p, zones)) else {
        return Some(if whole { 1440 } else { 0 });
    };
    if whole {
        // the day after the last one; some programs name the last one instead
        return Some((end.day - start.day).num_days().max(1) * 1440);
    }
    let seconds = end.unix(zones.here) - start.unix(zones.here);
    (seconds >= 0).then_some(seconds / 60)
}

/// The repetition: `UNTIL` becomes the last day in the event's own zone.
fn rule(c: &Component<'_>, e: &mut Entry, zones: &Zones) -> Option<()> {
    let named = |name: &str| {
        c.properties
            .iter()
            .filter(|p| p.name.as_str() == name)
            .count()
    };
    if named("RRULE") > 1 || named("EXRULE") > 0 {
        return None;
    }
    let Some(p) = prop(c, "RRULE") else {
        return Some(());
    };
    let (mut kept, mut until) = (Vec::new(), None);
    for part in p.val.as_str().trim().trim_end_matches(';').split(';') {
        let (name, value) = part.split_once('=')?;
        match name.to_ascii_uppercase().as_str() {
            "UNTIL" => until = Some(Stamp::parse(value, crate::Zone::named(&e.zone))?),
            name => kept.push(format!("{name}={}", value.to_ascii_uppercase())),
        }
    }
    e.rule = kept.join(";");
    if let Some(until) = until {
        let (mut day, minute) = in_own_zone(e, until, zones);
        if minute.is_some_and(|m| m < e.start_minute) {
            day = day.checked_sub_days(Days::new(1))?;
        }
        e.until = Some(date_of(day)?);
    }
    Some(())
}

/// `at` as a day (and minutes after midnight) of the zone `e` keeps its times in.
fn in_own_zone(e: &Entry, at: Stamp, zones: &Zones) -> (NaiveDate, Option<u16>) {
    if at.minute.is_none() || e.all_day {
        return (at.day, None);
    }
    let own = Zone::named(&e.zone).unwrap_or(zones.here);
    let (day, minute) = own.wall(at.unix(own));
    (day, Some(minute))
}

/// The days of `e` the property `p` names (`EXDATE`, `RDATE`: a list).
fn own_days(e: &Entry, p: &Property<'_>, zones: &Zones) -> Vec<Date> {
    let zone = param(p, "TZID").map(|name| zones.zone(name));
    let zone = zone.or_else(|| Zone::named(&e.zone));
    let all = p.val.as_str().split(',').take(MAX_EVENTS);
    let days = all.filter_map(|one| Stamp::parse(one, zone));
    days.filter_map(|at| date_of(in_own_zone(e, at, zones).0))
        .collect()
}

fn own_day(e: &Entry, p: &Property<'_>, zones: &Zones) -> Option<Date> {
    own_days(e, p, zones).first().copied()
}

/// The days added by name (`RDATE`), besides the first one and those of the rule.
fn more_days(c: &Component<'_>, e: &Entry, zones: &Zones) -> Vec<Date> {
    let added = c
        .properties
        .iter()
        .filter(|p| p.name.as_str().eq_ignore_ascii_case("RDATE"));
    let mut days: Vec<Date> = added.flat_map(|p| own_days(e, p, zones)).collect();
    days.sort();
    days.dedup();
    days.retain(|d| *d != e.date && day_of(*d).is_some());
    days.truncate(MAX_EVENTS / 8);
    days
}

/// The first alarm before the start, in minutes before it (whole days: before 9:00).
fn reminder(c: &Component<'_>, e: &Entry, start: Stamp, zones: &Zones) -> Option<u32> {
    let base = if e.all_day { MORNING } else { 0 };
    let alarms = c.components.iter().filter(|a| a.name == "VALARM");
    let before = alarms.filter_map(|a| {
        let p = prop(a, "TRIGGER")?;
        if param(p, "RELATED").is_some_and(|r| r.eq_ignore_ascii_case("END")) {
            return None;
        }
        let at = match duration(p.val.as_str()) {
            Some(minutes) => minutes,
            None => (stamp(p, zones)?.unix(zones.here) - start.unix(zones.here)) / 60,
        };
        let minutes = u32::try_from(base.checked_sub(at)?).ok();
        minutes.filter(|m| *m <= MAX_REMINDER)
    });
    before.max()
}
