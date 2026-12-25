//! Contract of the calendar service: the events of the person in front.
//!
//! The store belongs to the signed-in person who is in front (`session.state`); with
//! nobody in front, days are empty and nothing can be added. Titles are data written by
//! a person, not interface text.
//!
//! The shell's sheet and the helper work with single events ([`Day`], [`Add`], [`Edit`],
//! [`Remove`]); the calendar app with whole ones ([`Entry`]: place, note, repetition, time
//! zone, reminder) through [`Range`], [`Get`], [`Put`], [`Skip`], [`Import`] and [`All`]
//! (OFFEN-PLAN 11.14, 11.23a). A day or a range lists every occurrence of a series, in the
//! person's time zone (`datetime.timezone.name`).

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "calendar";
/// The texts of a reminder (`calendar.reminder.*`), for the shell that shows the notification.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-calendar", "locales/calendar");
/// The id of the calendar app: a reminder is its notification.
pub const APP: &str = "calendar";
/// Most events one day answer lists.
pub const MAX_DAY_EVENTS: usize = 16;
/// Longest title in bytes.
pub const MAX_TITLE: usize = 256;
/// Most events one person keeps.
pub const MAX_EVENTS: usize = 4096;
/// Longest place in bytes.
pub const MAX_PLACE: usize = 256;
/// Longest note in bytes.
pub const MAX_NOTE: usize = 2048;
/// Longest repetition rule in bytes.
pub const MAX_RULE: usize = 256;
/// Longest unique id (RFC 5545 `UID`) in bytes.
pub const MAX_UID: usize = 256;
/// Most days taken out of one series.
pub const MAX_SKIPPED: usize = 366;
/// Longest event in minutes (a leap year).
pub const MAX_MINUTES: u32 = 366 * 1440;
/// Earliest reminder in minutes before the start (four weeks).
pub const MAX_REMINDER: u32 = 28 * 1440;
/// Most days one [`Range`] asks for.
pub const MAX_RANGE_DAYS: u16 = 62;
/// Most occurrences one [`RangeReply`] lists.
pub const MAX_RANGE_EVENTS: usize = 512;
/// Most events one [`Import`] brings and one [`AllReply`] lists.
pub const MAX_BATCH: usize = 64;

/// A day of the Gregorian calendar.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub struct Date {
    /// Year (1970–2200).
    pub year: u16,
    /// Month (1–12).
    pub month: u8,
    /// Day of the month (1–31, checked against the month).
    pub day: u8,
}

/// One event as a day lists it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct DayEvent {
    /// Id of the event.
    pub id: u64,
    /// Start in minutes after midnight (0–1439).
    pub start_minute: u16,
    /// Length in minutes (0: no length).
    pub duration_minutes: u16,
    /// Title.
    pub title: String,
}

/// An event as the calendar app keeps it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Entry {
    /// The id other calendars know it by (RFC 5545 `UID`); empty: the service makes one.
    pub uid: String,
    /// Title.
    pub title: String,
    /// The day it begins, in its own `zone`.
    pub date: Date,
    /// Start in minutes after midnight (0 for a whole day).
    pub start_minute: u16,
    /// Length in minutes (≤ [`MAX_MINUTES`]; whole days for `all_day`).
    pub duration_minutes: u32,
    /// Whole days, the same everywhere on earth.
    pub all_day: bool,
    /// The time zone of the times (IANA name); empty: whatever time zone the person is in.
    pub zone: String,
    /// Where.
    pub place: String,
    /// Note.
    pub note: String,
    /// The repetition (value of an RFC 5545 `RRULE`, without `UNTIL`); empty: once.
    pub rule: String,
    /// The last day an occurrence may begin on.
    pub until: Option<Date>,
    /// The days of the series on which it does not take place.
    pub skipped: Vec<Date>,
    /// A reminder this many minutes before the start (of a whole day: before 9:00).
    pub reminder: Option<u32>,
}

/// One occurrence as a range lists it, in the person's time zone.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Occurrence {
    /// Id of the event.
    pub id: u64,
    /// The day it begins in the event's own time zone: names it in [`Skip`] and [`Put`].
    pub own: Date,
    /// The day it begins.
    pub date: Date,
    /// Start in minutes after midnight.
    pub start_minute: u16,
    /// Length in minutes.
    pub duration_minutes: u32,
    /// Whole days.
    pub all_day: bool,
    /// One of a series.
    pub series: bool,
    /// Title.
    pub title: String,
    /// Where.
    pub place: String,
}

/// `calendar.range` – what takes place on `days` days from `from` on, by start (at most
/// [`MAX_RANGE_EVENTS`]); also what began before and still lasts.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Range {
    /// The first day.
    pub from: Date,
    /// How many days (1–[`MAX_RANGE_DAYS`]).
    pub days: u16,
}

/// Answer to [`Range`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RangeReply {
    /// The occurrences.
    pub events: Vec<Occurrence>,
    /// More exist than were listed.
    pub more: bool,
}

/// `calendar.get` – one event with everything it has.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Get {
    /// Id of the event.
    pub id: u64,
}

/// Answer to [`Get`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct GetReply {
    /// The event; `None`: there is no such event (any more).
    pub event: Option<Entry>,
}

/// `calendar.put` – a new event, another content for one, or an event of its own in the
/// place of one occurrence of a series.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Put {
    /// The event it is from now on; `None`: a new one.
    pub id: Option<u64>,
    /// The occurrence (event, own day) that no longer takes place because of it.
    pub instead_of: Option<(u64, Date)>,
    /// What it is.
    pub event: Entry,
}

/// `calendar.skip` – one occurrence of a series does not take place.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Skip {
    /// Id of the series.
    pub id: u64,
    /// The occurrence's own day ([`Occurrence::own`]).
    pub own: Date,
}

/// `calendar.import` – events of another calendar (at most [`MAX_BATCH`]). One whose `uid` is
/// already there takes that one's place; what is out of range is left out and counted.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Import {
    /// The events.
    pub events: Vec<Entry>,
}

/// Answer to [`Import`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ImportReply {
    /// New ones.
    pub added: u16,
    /// Ones that took the place of an earlier version.
    pub changed: u16,
    /// Ones that could not be taken.
    pub refused: u16,
    /// Nothing was kept: nobody is in front, or the store could not be written.
    pub unavailable: bool,
}

/// `calendar.all` – the events themselves, by id (at most [`MAX_BATCH`]), to write them out.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct All {
    /// Only events with a larger id (0: from the first).
    pub after: u64,
}

/// Answer to [`All`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AllReply {
    /// The events with their ids.
    pub events: Vec<(u64, Entry)>,
    /// More follow after the last one.
    pub more: bool,
}

/// `calendar.day` – the events of one day, by start time (at most [`MAX_DAY_EVENTS`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Day {
    /// The day.
    pub date: Date,
}

/// Answer to [`Day`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DayReply {
    /// The events.
    pub events: Vec<DayEvent>,
    /// More events exist than were listed.
    pub more: bool,
}

/// `calendar.add` – a new event.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Add {
    /// The day.
    pub date: Date,
    /// Start in minutes after midnight.
    pub start_minute: u16,
    /// Length in minutes (≤ 1440).
    pub duration_minutes: u16,
    /// Title (≤ [`MAX_TITLE`] bytes, not empty).
    pub title: String,
}

/// `calendar.edit` – changes an event; it keeps its id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    /// Id of the event.
    pub id: u64,
    /// What it is from now on, checked like a new one.
    pub event: Add,
}

/// `calendar.remove` – removes an event.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remove {
    /// Id of the event.
    pub id: u64,
}

/// How [`Add`], [`Edit`], [`Remove`], [`Put`] or [`Skip`] went.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum CalendarOutcome {
    /// Done; the id of the event.
    Done(u64),
    /// A field is out of range.
    Invalid,
    /// No such event.
    Unknown,
    /// Nobody is in front.
    NoUser,
    /// The person's store is full or could not be written.
    Unavailable,
}

/// Answer to [`Add`], [`Edit`], [`Remove`], [`Put`] and [`Skip`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalendarReply {
    /// The result.
    pub outcome: CalendarOutcome,
}

/// `calendar.changed` – the events of the person in front changed (or the person did).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Changed {}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(
    Date,
    DayEvent,
    Day,
    DayReply,
    Add,
    Edit,
    Remove,
    CalendarReply,
    Changed,
    Entry,
    Occurrence,
    Range,
    RangeReply,
    Get,
    GetReply,
    Put,
    Skip,
    Import,
    ImportReply,
    All,
    AllReply
);

macro_rules! call {
    ($t:ty, $m:literal, $r:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $m;
            type Reply = $r;
        }
    };
}
call!(Day, "day", DayReply);
call!(Add, "add", CalendarReply);
call!(Edit, "edit", CalendarReply);
call!(Remove, "remove", CalendarReply);
call!(Range, "range", RangeReply);
call!(Get, "get", GetReply);
call!(Put, "put", CalendarReply);
call!(Skip, "skip", CalendarReply);
call!(Import, "import", ImportReply);
call!(All, "all", AllReply);

impl Topic for Changed {
    const TOPIC: &'static str = "calendar.changed";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn messages_round_trip() {
        let add = Add {
            date: Date {
                year: 2026,
                month: 11,
                day: 24,
            },
            start_minute: 9 * 60,
            duration_minutes: 30,
            title: "اجتماع".into(),
        };
        assert_eq!(decode::<Add>(&encode(&add).unwrap()).unwrap(), add);
        let edit = Edit { id: 7, event: add };
        assert_eq!(decode::<Edit>(&encode(&edit).unwrap()).unwrap(), edit);
        let reply = DayReply {
            events: vec![DayEvent {
                id: 1,
                start_minute: 540,
                duration_minutes: 30,
                title: "x".into(),
            }],
            more: false,
        };
        assert_eq!(decode::<DayReply>(&encode(&reply).unwrap()).unwrap(), reply);
        let own = Date {
            year: 2026,
            month: 11,
            day: 24,
        };
        let entry = Entry {
            uid: "a@b".into(),
            title: "اجتماع".into(),
            date: own,
            duration_minutes: 30,
            zone: "Europe/Berlin".into(),
            rule: "FREQ=WEEKLY".into(),
            until: Some(own),
            skipped: vec![own],
            reminder: Some(10),
            ..Entry::default()
        };
        let put = Put {
            id: None,
            instead_of: Some((3, own)),
            event: entry.clone(),
        };
        assert_eq!(decode::<Put>(&encode(&put).unwrap()).unwrap(), put);
        let all = AllReply {
            events: vec![(3, entry)],
            more: true,
        };
        assert_eq!(decode::<AllReply>(&encode(&all).unwrap()).unwrap(), all);
        let r = CalendarReply {
            outcome: CalendarOutcome::Done(7),
        };
        assert_eq!(decode::<CalendarReply>(&encode(&r).unwrap()).unwrap(), r);
    }
}
