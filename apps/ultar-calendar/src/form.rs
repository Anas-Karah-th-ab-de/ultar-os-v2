//! What stands in the form of an event, and the event it makes: typed times, whole days, how
//! it repeats. Nothing here touches the window.

use crate::days::{shift, week_of};
use ultar_bus::messages::calendar::{Date, Entry, Occurrence, Put, MAX_REMINDER};
use ultar_i18n::calendar::WeekStart;
use ultar_ical::zone::Zone;
use ultar_ical::{date_of, day_of, own_zone, DAY};

/// The letters of the days in a rule, in the order of [`week_of`] for a week from Sunday.
const LETTERS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

/// How an event repeats, as the form offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repeat {
    /// Once.
    Never,
    /// Every day.
    Daily,
    /// Every week, or every second one, on these days (from Sunday).
    Weekly {
        /// Every second week.
        second: bool,
        /// The days.
        days: [bool; 7],
    },
    /// Every month on the same day.
    Monthly,
    /// Every year.
    Yearly,
    /// A rule the form has no words for (from another calendar): kept as it is.
    Other(String),
}

impl Repeat {
    /// The words of the choice, in its order ([`Repeat::index`]).
    pub const KEYS: [&'static str; 7] = [
        "calendar.repeat.never",
        "calendar.repeat.daily",
        "calendar.repeat.weekly",
        "calendar.repeat.second",
        "calendar.repeat.monthly",
        "calendar.repeat.yearly",
        "calendar.repeat.other",
    ];

    /// The place in the choice.
    pub fn index(&self) -> usize {
        match self {
            Repeat::Never => 0,
            Repeat::Daily => 1,
            Repeat::Weekly { second: false, .. } => 2,
            Repeat::Weekly { second: true, .. } => 3,
            Repeat::Monthly => 4,
            Repeat::Yearly => 5,
            Repeat::Other(_) => 6,
        }
    }

    /// The choice `index` for an event that begins on `date`; `rule` is the one it came with.
    pub fn at(index: usize, date: Date, rule: &str) -> Repeat {
        let mut days = [false; 7];
        days[weekday(date)] = true;
        match index {
            1 => Repeat::Daily,
            2 | 3 => Repeat::Weekly {
                second: index == 3,
                days,
            },
            4 => Repeat::Monthly,
            5 => Repeat::Yearly,
            6 => Repeat::Other(rule.to_owned()),
            _ => Repeat::Never,
        }
    }

    /// What the rule of an event that begins on `date` says.
    pub fn of(rule: &str, date: Date) -> Repeat {
        let parts: Vec<&str> = rule
            .split(';')
            .filter(|p| !p.starts_with("WKST="))
            .collect();
        let value = |name: &str| parts.iter().find_map(|p| p.strip_prefix(name));
        let known = ["FREQ=", "INTERVAL=", "BYDAY="];
        let plain = parts.iter().all(|p| known.iter().any(|k| p.starts_with(k)));
        let every = value("INTERVAL=").map_or(Some(1), |n| n.parse::<u16>().ok());
        let mut days = [false; 7];
        days[weekday(date)] = true;
        let mut named = value("BYDAY=").into_iter().flat_map(|v| v.split(','));
        let read = named.all(|d| match LETTERS.iter().position(|l| *l == d) {
            Some(i) => {
                days[i] = true;
                true
            }
            None => false,
        });
        let other = Repeat::Other(rule.to_owned());
        let days_named = value("BYDAY=").is_some();
        match (value("FREQ="), every) {
            _ if rule.is_empty() => Repeat::Never,
            _ if !plain || !read => other,
            (Some("WEEKLY"), Some(n @ (1 | 2))) => Repeat::Weekly {
                second: n == 2,
                days,
            },
            (Some("DAILY"), Some(1)) if !days_named => Repeat::Daily,
            (Some("MONTHLY"), Some(1)) if !days_named => Repeat::Monthly,
            (Some("YEARLY"), Some(1)) if !days_named => Repeat::Yearly,
            _ => other,
        }
    }

    /// The rule for an event that begins on `date`.
    pub fn rule(&self, date: Date) -> String {
        match self {
            Repeat::Never => String::new(),
            Repeat::Daily => "FREQ=DAILY".into(),
            Repeat::Monthly => "FREQ=MONTHLY".into(),
            Repeat::Yearly => "FREQ=YEARLY".into(),
            Repeat::Other(rule) => rule.clone(),
            Repeat::Weekly { second, days } => {
                let every = if *second { ";INTERVAL=2" } else { "" };
                let on = |i: &usize| days[*i] || *i == weekday(date);
                let on: Vec<&str> = (0..7).filter(on).map(|i| LETTERS[i]).collect();
                match on.len() {
                    1 => format!("FREQ=WEEKLY{every}"),
                    _ => format!("FREQ=WEEKLY{every};BYDAY={}", on.join(",")),
                }
            }
        }
    }
}

/// The place of `date` in a week from Sunday.
pub fn weekday(date: Date) -> usize {
    week_of(date, WeekStart::Sunday).unwrap_or(0)
}

/// Minutes after midnight of a typed time: `9`, `9:30`, `09.30`, `930`, also with Arabic digits.
pub fn minute_of(text: &str) -> Option<u16> {
    let western = |c: char| match c {
        '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
        '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
        c => c,
    };
    let text: String = text.trim().chars().map(western).collect();
    let (hour, minute) = match text.split_once([':', '.', '٫', ' ']) {
        Some((h, m)) => (h, m),
        None if text.len() > 2 => text.split_at_checked(text.len() - 2)?,
        None => (text.as_str(), "0"),
    };
    let number = |t: &str| {
        let digits = !t.is_empty() && t.len() <= 2 && t.bytes().all(|b| b.is_ascii_digit());
        t.parse::<u16>().ok().filter(|_| digits)
    };
    let (hour, minute) = (number(hour)?, number(minute)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// Minutes after midnight of a time typed to its end: `10:3` on the way to `10:30` is none.
fn finished(text: &str) -> Option<u16> {
    let digits = text.trim().chars().filter(|c| c.is_numeric()).count();
    let minutes = text
        .trim()
        .chars()
        .rev()
        .take_while(|c| c.is_numeric())
        .count();
    minute_of(text).filter(|_| digits >= 3 && minutes >= 2)
}

/// `minute` as the form writes it.
pub fn time_text(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// What is wrong with the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// No title.
    Title,
    /// The start is no time.
    Start,
    /// The end is no time, or before the start.
    End,
    /// The last day of the series is before the first.
    Until,
    /// The service cannot keep it (a text too long).
    Other,
}

impl Fault {
    /// Its words.
    pub fn key(self) -> &'static str {
        match self {
            Fault::Title => "calendar.fault.title",
            Fault::Start => "calendar.fault.time",
            Fault::End => "calendar.fault.end",
            Fault::Until => "calendar.fault.until",
            Fault::Other => "calendar.fault.other",
        }
    }
}

/// One end of the event: the day and the time as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    /// The day.
    pub date: Date,
    /// The time.
    pub time: String,
}

/// The form of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// The event it changes; `None`: a new one.
    pub id: Option<u64>,
    /// The occurrence it takes the place of.
    pub instead_of: Option<(u64, Date)>,
    /// Title, place and note as typed.
    pub title: String,
    /// Where.
    pub place: String,
    /// Note, in one line.
    pub note: String,
    /// Whole days.
    pub all_day: bool,
    /// The start.
    pub from: Point,
    /// The end (of whole days: the last one).
    pub to: Point,
    /// How it repeats.
    pub repeat: Repeat,
    /// The last day it may begin on.
    pub until: Option<Date>,
    /// The reminder, in minutes before.
    pub reminder: Option<u32>,
    /// The last start time that was typed to its end: the end keeps its distance to it.
    settled: Option<u16>,
    /// What the event has besides (its id elsewhere, its zone, the note with its lines).
    base: Entry,
    /// The zone the times of the form are in.
    zone: Zone,
}

/// Reminders the form offers, in minutes before the start.
pub const REMINDERS: [Option<u32>; 7] = [
    None,
    Some(0),
    Some(10),
    Some(30),
    Some(60),
    Some(DAY),
    Some(7 * DAY),
];
/// Reminders of whole days: on the day at nine, the day before, a week before.
pub const DAY_REMINDERS: [Option<u32>; 4] = [None, Some(0), Some(DAY), Some(7 * DAY)];

impl Form {
    /// A new event on `date`, from the next full hour if that is today, else from nine.
    pub fn new(date: Date, now: Option<u16>, zone: Zone) -> Form {
        let start = now.map_or(9 * 60, |m| ((m / 60 + 1) * 60).min(23 * 60));
        let base = Entry {
            date,
            start_minute: start,
            duration_minutes: 60,
            zone: zone.name().to_owned(),
            reminder: Some(10),
            ..Entry::default()
        };
        Form::of(None, base, zone)
    }

    /// The form of the event `id`. A series keeps its own zone, a single event is shown in
    /// `here`.
    pub fn of(id: Option<u64>, mut e: Entry, here: Zone) -> Form {
        let own = own_zone(&e, here);
        let zone = if e.rule.is_empty() { here } else { own };
        if let (false, Some(day)) = (e.all_day, day_of(e.date)) {
            let (day, minute) = zone.wall(own.unix(day, e.start_minute));
            e.date = date_of(day).unwrap_or(e.date);
            e.start_minute = minute;
        }
        let from = Point {
            date: e.date,
            time: time_text(if e.all_day { 9 * 60 } else { e.start_minute }),
        };
        Form {
            id,
            instead_of: None,
            title: e.title.clone(),
            place: e.place.clone(),
            note: e.note.replace(['\n', '\t'], " "),
            all_day: e.all_day,
            to: end_of(&e, zone),
            repeat: Repeat::of(&e.rule, e.date),
            until: e.until,
            reminder: e.reminder,
            settled: finished(&from.time),
            from,
            base: e,
            zone,
        }
    }

    /// The form for one occurrence of the series `id`: an event of its own in its place.
    pub fn instead(id: u64, e: Entry, one: &Occurrence, here: Zone) -> Form {
        let single = Entry {
            uid: String::new(),
            date: if e.all_day { one.own } else { one.date },
            start_minute: one.start_minute,
            zone: if e.all_day {
                String::new()
            } else {
                here.name().to_owned()
            },
            rule: String::new(),
            until: None,
            skipped: Vec::new(),
            ..e
        };
        Form {
            instead_of: Some((id, one.own)),
            ..Form::of(None, single, here)
        }
    }

    /// The zone the times are in, when it is not the person's.
    pub fn foreign_zone(&self, here: Zone) -> Option<&'static str> {
        let own = !self.all_day && !self.base.zone.is_empty() && self.zone != here;
        own.then(|| self.zone.name())
    }

    /// The rule it came with.
    pub fn first_rule(&self) -> &str {
        &self.base.rule
    }

    /// Whether the choice of repetitions has the rule it came with.
    pub fn has_other_rule(&self) -> bool {
        matches!(
            Repeat::of(&self.base.rule, self.base.date),
            Repeat::Other(_)
        )
    }

    /// Another first day: the end moves along, and so does the day of a weekly event.
    pub fn starts_on(&mut self, date: Date) {
        let (Some(old), Some(new), Some(end)) =
            (day_of(self.from.date), day_of(date), day_of(self.to.date))
        else {
            return;
        };
        if let Repeat::Weekly { days, .. } = &mut self.repeat {
            days[weekday(self.from.date)] = false;
            days[weekday(date)] = true;
        }
        self.from.date = date;
        let moved = end.checked_add_signed(new - old).and_then(date_of);
        self.to.date = moved.unwrap_or(date);
    }

    /// Another start time as typed: once it is one, the end moves along.
    pub fn starts_at(&mut self, text: &str) {
        self.from.time = text.to_owned();
        let Some(now) = finished(text) else {
            return;
        };
        let (Some(before), Some(end)) = (self.settled.replace(now), minute_of(&self.to.time))
        else {
            return;
        };
        let day = i32::from(DAY as u16);
        let moved = i32::from(end) + i32::from(now) - i32::from(before);
        self.to.time = time_text(moved.rem_euclid(day) as u16);
        if let Some(date) = shift(self.to.date, i64::from(moved.div_euclid(day))) {
            self.to.date = date;
        }
    }

    /// Whole days or not; the reminder becomes one the choice has.
    pub fn whole(&mut self, on: bool) {
        if self.all_day == on {
            return;
        }
        self.all_day = on;
        self.reminder = match self.reminder {
            None => None,
            Some(_) if on => Some(DAY),
            Some(_) => Some(10),
        };
    }

    /// The event the form makes.
    pub fn entry(&self) -> Result<Entry, Fault> {
        let title = self.title.trim();
        if title.is_empty() {
            return Err(Fault::Title);
        }
        let (start_minute, duration_minutes) = self.times()?;
        if self.repeat != Repeat::Never && self.until.is_some_and(|u| u < self.from.date) {
            return Err(Fault::Until);
        }
        let same_note = self.note == self.base.note.replace(['\n', '\t'], " ");
        let series = self.repeat != Repeat::Never;
        let floating = self.base.zone.is_empty() && !self.base.uid.is_empty();
        let entry = Entry {
            title: title.to_owned(),
            place: self.place.trim().to_owned(),
            note: if same_note {
                self.base.note.clone()
            } else {
                self.note.trim().to_owned()
            },
            all_day: self.all_day,
            date: self.from.date,
            start_minute,
            duration_minutes,
            zone: if self.all_day || (floating && !self.base.all_day) {
                String::new()
            } else {
                self.zone.name().to_owned()
            },
            rule: self.repeat.rule(self.from.date),
            until: self.until.filter(|_| series),
            skipped: if series {
                self.base.skipped.clone()
            } else {
                Vec::new()
            },
            reminder: self.reminder.filter(|r| *r <= MAX_REMINDER),
            uid: self.base.uid.clone(),
        };
        if ultar_ical::check(&entry) {
            Ok(entry)
        } else {
            Err(Fault::Other)
        }
    }

    /// Start minute and length.
    fn times(&self) -> Result<(u16, u32), Fault> {
        let (Some(first), Some(last)) = (day_of(self.from.date), day_of(self.to.date)) else {
            return Err(Fault::Start);
        };
        if self.all_day {
            let days = (last - first).num_days() + 1;
            let days = u32::try_from(days).ok().filter(|d| (1..=366).contains(d));
            return Ok((0, days.ok_or(Fault::End)? * DAY));
        }
        let start = minute_of(&self.from.time).ok_or(Fault::Start)?;
        let end = minute_of(&self.to.time).ok_or(Fault::End)?;
        let length = (self.zone.unix(last, end) - self.zone.unix(first, start)) / 60;
        let length = u32::try_from(length).ok().filter(|m| *m <= 366 * DAY);
        Ok((start, length.ok_or(Fault::End)?))
    }

    /// The call that keeps it.
    pub fn put(&self) -> Result<Put, Fault> {
        Ok(Put {
            id: self.id,
            instead_of: self.instead_of,
            event: self.entry()?,
        })
    }
}

/// The end of `e`, whose times are in `zone`.
fn end_of(e: &Entry, zone: Zone) -> Point {
    if e.all_day {
        let days = (e.duration_minutes / DAY).max(1) - 1;
        return Point {
            date: ultar_ical::later(e.date, days).unwrap_or(e.date),
            time: time_text(10 * 60),
        };
    }
    let start = day_of(e.date).map_or(0, |d| zone.unix(d, e.start_minute));
    let (day, minute) = zone.wall(start + i64::from(e.duration_minutes) * 60);
    Point {
        date: date_of(day).unwrap_or(e.date),
        time: time_text(minute),
    }
}

#[cfg(test)]
#[path = "form_tests.rs"]
mod tests;
