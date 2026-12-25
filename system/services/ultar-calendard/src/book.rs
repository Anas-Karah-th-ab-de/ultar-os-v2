//! One person's events, without the bus and without a clock.

use crate::old;
use serde::{Deserialize, Serialize};
use ultar_bus::messages::calendar::{
    Add, AllReply, CalendarOutcome, Date, DayEvent, DayReply, Entry, ImportReply, Occurrence, Put,
    RangeReply, MAX_BATCH, MAX_DAY_EVENTS, MAX_EVENTS, MAX_RANGE_DAYS, MAX_RANGE_EVENTS,
    MAX_SKIPPED,
};
use ultar_ical::rule::counts_far;
use ultar_ical::zone::Zone;
use ultar_ical::{check, day_of, occurrences, part, reminder_due, When, DAY};

/// So many series may count far ([`counts_far`]): a file full of them would keep everybody waiting.
const MOST_FAR: usize = 256;

/// One person's events.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    next_id: u64,
    events: Vec<(u64, Entry)>,
}

/// A reminder that is due.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Due {
    /// When, in seconds since 1970.
    pub at: i64,
    /// When what it reminds of is over, in seconds since 1970.
    pub ends: i64,
    /// When that takes place, in the person's time zone.
    pub when: When,
    /// Whole days.
    pub all_day: bool,
    /// Title.
    pub title: String,
    /// Where.
    pub place: String,
}

/// An event of one day as the shell's sheet writes it.
fn as_entry(add: Add) -> Entry {
    Entry {
        title: add.title,
        date: add.date,
        start_minute: add.start_minute,
        duration_minutes: add.duration_minutes.into(),
        ..Entry::default()
    }
}

impl Book {
    /// The events of the file kept before; `uid` gives each its id for other calendars.
    pub fn from_old(book: old::Book, uid: impl Fn() -> String) -> Option<Book> {
        let (next_id, mut events) = book.entries()?;
        events.iter_mut().for_each(|(_, e)| e.uid = uid());
        Some(Book { next_id, events }).filter(Book::is_valid)
    }

    /// A book read from disk is checked before it is used.
    pub fn is_valid(&self) -> bool {
        let known = |(id, e): &(u64, Entry)| *id <= self.next_id && check(e);
        self.events.len() <= MAX_EVENTS && self.events.iter().all(known)
    }

    /// Whether nothing is in it.
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    fn found(&mut self, id: u64) -> Option<&mut Entry> {
        self.events
            .iter_mut()
            .find(|(i, _)| *i == id)
            .map(|(_, e)| e)
    }

    /// What takes place on `days` days from `from` on, for somebody in `here`.
    pub fn range(&self, from: Date, days: u16, here: Zone) -> RangeReply {
        let days = u32::from(days.min(MAX_RANGE_DAYS));
        let mut all: Vec<(i64, Occurrence)> = Vec::new();
        let mut more = false;
        for (id, e) in &self.events {
            let there = occurrences(e, from, days, here).into_iter();
            all.extend(there.map(|w| (w.unix, occurrence(*id, e, &w))));
            // (series that last a year have hundreds each: never all of them at once)
            if all.len() > 2 * MAX_RANGE_EVENTS {
                more |= first_ones(&mut all);
            }
        }
        more |= first_ones(&mut all);
        RangeReply {
            more,
            events: all.into_iter().map(|(_, o)| o).collect(),
        }
    }

    /// The events of `date` by start time, for the shell's sheet. One that began before is
    /// there from midnight on.
    pub fn day(&self, date: Date, here: Zone) -> DayReply {
        let range = self.range(date, 1, here);
        let more = range.events.len() > MAX_DAY_EVENTS || range.more;
        let events = range.events.into_iter().take(MAX_DAY_EVENTS).map(|o| {
            let began = o.date == date;
            DayEvent {
                id: o.id,
                start_minute: if began { o.start_minute } else { 0 },
                duration_minutes: o.duration_minutes.min(DAY) as u16,
                title: o.title,
            }
        });
        DayReply {
            events: events.collect(),
            more,
        }
    }

    /// The event `id`.
    pub fn get(&self, id: u64) -> Option<Entry> {
        self.events
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, e)| e.clone())
    }

    /// The events with an id after `after`, a page of them.
    pub fn all(&self, after: u64) -> AllReply {
        let later = self.events.iter().filter(|(id, _)| *id > after);
        let mut events: Vec<&(u64, Entry)> = later.collect();
        events.sort_by_key(|(id, _)| *id);
        AllReply {
            more: events.len() > MAX_BATCH,
            events: events.into_iter().take(MAX_BATCH).cloned().collect(),
        }
    }

    /// Whether `event` may be kept: in order, and not one series too many that counts far.
    fn takes(&self, event: &Entry) -> bool {
        let far = |e: &Entry| counts_far(&e.rule);
        let many = || self.events.iter().filter(|(_, e)| far(e)).count() >= MOST_FAR;
        check(event) && !(far(event) && many())
    }

    fn insert(&mut self, event: Entry) -> CalendarOutcome {
        if self.events.len() >= MAX_EVENTS {
            return CalendarOutcome::Unavailable;
        }
        self.next_id += 1;
        self.events.push((self.next_id, event));
        CalendarOutcome::Done(self.next_id)
    }

    /// Adds an event of the shell's kind (checked), known to others as `uid`.
    pub fn add(&mut self, add: Add, uid: String) -> CalendarOutcome {
        let event = Entry {
            uid,
            ..as_entry(add)
        };
        if event.duration_minutes > DAY || !check(&event) {
            return CalendarOutcome::Invalid;
        }
        self.insert(event)
    }

    /// Changes day, time and title of an event, for somebody in `here`; the rest stays. A
    /// refused change leaves it as it was.
    pub fn edit(&mut self, id: u64, to: Add, here: Zone) -> CalendarOutcome {
        let Some(event) = self.found(id) else {
            return CalendarOutcome::Unknown;
        };
        let to = as_entry(to);
        let whole = event.all_day && to.start_minute == 0 && to.duration_minutes % DAY == 0;
        let zone = if event.zone.is_empty() {
            ""
        } else {
            here.name()
        };
        let next = Entry {
            title: to.title,
            date: to.date,
            start_minute: to.start_minute,
            duration_minutes: to.duration_minutes,
            all_day: whole,
            zone: zone.to_owned(),
            ..event.clone()
        };
        if next.duration_minutes > DAY || !check(&next) {
            return CalendarOutcome::Invalid;
        }
        *event = next;
        CalendarOutcome::Done(id)
    }

    /// Removes an event, with all its occurrences.
    pub fn remove(&mut self, id: u64) -> CalendarOutcome {
        match self.events.iter().position(|(i, _)| *i == id) {
            Some(i) => {
                self.events.remove(i);
                CalendarOutcome::Done(id)
            }
            None => CalendarOutcome::Unknown,
        }
    }

    /// Keeps a whole event: a new one, another content, or one in the place of an occurrence.
    /// `uid` is for a new one that brings none.
    pub fn put(&mut self, put: Put, uid: String) -> CalendarOutcome {
        let mut event = put.event;
        if !self.takes(&event) {
            return CalendarOutcome::Invalid;
        }
        if let Some((series, own)) = put.instead_of {
            let skipped = self.skip(series, own);
            if !matches!(skipped, CalendarOutcome::Done(_)) {
                return skipped;
            }
        }
        let Some(id) = put.id else {
            if event.uid.is_empty() {
                event.uid = uid;
            }
            return self.insert(event);
        };
        let Some(old) = self.found(id) else {
            return CalendarOutcome::Unknown;
        };
        if event.uid.is_empty() {
            event.uid = std::mem::take(&mut old.uid);
        }
        *old = event;
        CalendarOutcome::Done(id)
    }

    /// One occurrence of a series does not take place.
    pub fn skip(&mut self, id: u64, own: Date) -> CalendarOutcome {
        let Some(event) = self.found(id) else {
            return CalendarOutcome::Unknown;
        };
        if event.rule.is_empty() || day_of(own).is_none() {
            return CalendarOutcome::Invalid;
        }
        if !event.skipped.contains(&own) {
            if event.skipped.len() >= MAX_SKIPPED {
                return CalendarOutcome::Unavailable;
            }
            event.skipped.push(own);
            event.skipped.sort();
        }
        CalendarOutcome::Done(id)
    }

    /// Takes events of another calendar. One known by its `uid` takes the place of the earlier
    /// version (its reminder stays, unless it brings one); a changed occurrence of a series
    /// that is here takes the place of that occurrence.
    pub fn import(&mut self, events: Vec<Entry>, uid: impl Fn() -> String) -> ImportReply {
        let mut out = ImportReply::default();
        for (i, mut event) in events.into_iter().enumerate() {
            if i >= MAX_BATCH || !self.takes(&event) {
                out.refused += 1;
                continue;
            }
            if let Some((series, day)) = part(&event.uid) {
                let known = |(_, e): &&(u64, Entry)| e.uid == series && !e.rule.is_empty();
                if let Some(id) = self.events.iter().find(known).map(|(id, _)| *id) {
                    self.skip(id, day);
                }
            }
            if event.uid.is_empty() {
                event.uid = uid();
            }
            if let Some((_, old)) = self.events.iter_mut().find(|(_, e)| e.uid == event.uid) {
                event.reminder = event.reminder.or(old.reminder);
                *old = event;
                out.changed += 1;
            } else if matches!(self.insert(event), CalendarOutcome::Done(_)) {
                out.added += 1;
            } else {
                out.refused += 1;
            }
        }
        out
    }

    /// The reminders due after `from` and up to `to` (seconds since 1970), the first one first.
    pub fn reminders(&self, from: i64, to: i64, here: Zone) -> Vec<Due> {
        let mut out = Vec::new();
        let span = u32::try_from((to - from) / 86_400).unwrap_or(0);
        let first = here.wall(from).0.pred_opt().and_then(ultar_ical::date_of);
        let Some(first) = first else {
            return out;
        };
        for (_, e) in &self.events {
            let Some(before) = e.reminder else {
                continue;
            };
            for when in occurrences(e, first, span + before / DAY + 4, here) {
                let at = reminder_due(e, &when);
                let Some(at) = at.filter(|at| (from + 1..=to).contains(at)) else {
                    continue;
                };
                out.push(Due {
                    at,
                    ends: when.unix + i64::from(e.duration_minutes) * 60,
                    when,
                    all_day: e.all_day,
                    title: e.title.clone(),
                    place: e.place.clone(),
                });
            }
        }
        out.sort_by_key(|d| (d.at, d.when.unix));
        out
    }
}

/// Leaves the first [`MAX_RANGE_EVENTS`] of `all` by their start; whether there were more.
fn first_ones(all: &mut Vec<(i64, Occurrence)>) -> bool {
    all.sort_by_key(|(unix, o)| (*unix, !o.all_day, o.id));
    let more = all.len() > MAX_RANGE_EVENTS;
    all.truncate(MAX_RANGE_EVENTS);
    more
}

fn occurrence(id: u64, e: &Entry, w: &When) -> Occurrence {
    Occurrence {
        id,
        own: w.own,
        date: w.date,
        start_minute: w.start_minute,
        duration_minutes: e.duration_minutes,
        all_day: e.all_day,
        series: !e.rule.is_empty(),
        title: e.title.clone(),
        place: e.place.clone(),
    }
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
