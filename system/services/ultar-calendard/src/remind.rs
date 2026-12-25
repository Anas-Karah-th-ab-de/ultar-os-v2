//! Reminders: which are due, and the notification that says so.
//!
//! The service runs while a reminder is due within the next hours ([`AHEAD`]); the service
//! manager starts it every twelve hours and at every sign-in to look (`calendard.toml`). Up to
//! when reminders were given is kept beside the book, so that none comes twice and one whose
//! time passed while the device was off is made good as long as the event is not over.

use crate::book::{Book, Due};
use ultar_bus::messages::calendar::{Date, APP};
use ultar_bus::messages::notify::{Action, Body, Category, Post, Urgency, OPEN_APP};
use ultar_bus::{Text, TextArg};
use ultar_i18n::calendar::Date as Day;
use ultar_ical::zone::Zone;
use ultar_ical::{date_of, later};

/// How far ahead the service looks and stays for a reminder, in seconds: more than the time
/// until the service manager starts it again.
pub const AHEAD: i64 = 13 * 3600;
/// An event without a length counts as going on for so long after its start.
const FRESH: i64 = 15 * 60;
/// Most reminders given at once; of more only the last ones.
const AT_ONCE: usize = 8;
/// Longest title with the place beside it (the notification service takes 512 bytes).
const LONGEST: usize = 500;
/// A clock put back by more than this starts anew.
const BACK: i64 = 86_400;

/// Up to when reminders were given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reminders {
    /// Up to this moment, in seconds since 1970.
    pub given: i64,
    /// The next one within [`AHEAD`].
    next: Option<i64>,
    /// When that was looked up.
    looked: i64,
}

impl Reminders {
    /// All up to `given` were given.
    pub fn since(given: i64) -> Reminders {
        Reminders {
            given,
            next: None,
            looked: i64::MIN,
        }
    }

    /// Whether the service has to stay for one.
    pub fn waiting(&self) -> bool {
        self.next.is_some()
    }

    /// Looks up the next one (the book, the time zone or the hour changed).
    pub fn look(&mut self, book: &Book, now: i64, here: Zone) {
        self.looked = now;
        self.next = book
            .reminders(self.given.max(now), now + AHEAD, here)
            .first()
            .map(|d| d.at);
    }

    /// The reminders to give now.
    pub fn take(&mut self, book: &Book, now: i64, here: Zone) -> Vec<Due> {
        if now < self.given - BACK {
            self.given = now;
        }
        let quiet = self.next.is_none_or(|next| next > now);
        if quiet && self.looked != i64::MIN && (0..3600).contains(&(now - self.looked)) {
            return Vec::new();
        }
        let mut due = book.reminders(self.given.min(now), now, here);
        due.retain(|d| d.ends.max(d.when.unix + FRESH) > now);
        let first = due.len().saturating_sub(AT_ONCE);
        self.given = self.given.max(now);
        self.look(book, now, here);
        due.split_off(first)
    }
}

/// The time as whoever reads the notification reads it (`datetime.clock_format`).
fn clock(minute: u16) -> TextArg {
    TextArg::Key(ultar_i18n::session::clock_key(minute))
}

/// Weekday, day and month of `date` as arguments.
fn day_words(date: Date) -> Vec<TextArg> {
    let day = Day::new(date.year.into(), date.month, date.day);
    let weekday = day.map_or("mon", |d| d.weekday().id());
    vec![
        TextArg::Key(format!("cal.day.{weekday}")),
        TextArg::Verbatim(date.day.to_string()),
        TextArg::Key(format!("cal.month.{}", date.month)),
    ]
}

/// When `due` takes place, said at `now`.
fn words(due: &Due, now: i64, here: Zone) -> Text {
    let today = date_of(here.wall(now).0);
    let begins = Some(due.when.date);
    let tomorrow = today.and_then(|d| later(d, 1));
    let (key, args) = if due.all_day {
        match begins {
            d if d == tomorrow => ("whole_tomorrow", Vec::new()),
            d if d > tomorrow => ("whole_day", day_words(due.when.date)),
            _ => ("whole_today", Vec::new()),
        }
    } else {
        let time = clock(due.when.start_minute);
        match begins {
            _ if (0..60).contains(&(now - due.when.unix)) => ("now", Vec::new()),
            _ if due.when.unix < now => ("running", vec![time]),
            d if d == today => ("today", vec![time]),
            d if d == tomorrow => ("tomorrow", vec![time]),
            _ => {
                let mut args = day_words(due.when.date);
                args.push(time);
                ("day", args)
            }
        }
    };
    let text = Text::key(&format!("calendar.reminder.{key}"));
    args.into_iter().fold(text, Text::with)
}

/// The notification for `due`: the calendar app's, with "Open".
pub fn post(due: &Due, now: i64, here: Zone) -> Post {
    let short = due.title.len() + due.place.len() < LONGEST;
    let title = if due.place.is_empty() || !short {
        due.title.clone()
    } else {
        format!("{} · {}", due.title, due.place)
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: APP.to_owned(),
        title: Text::key("calendar.reminder.title").with(TextArg::Verbatim(title)),
        body: Body::Localized(words(due, now, here)),
        actions: vec![Action {
            id: OPEN_APP.to_owned(),
            label: Text::key("calendar.reminder.open"),
        }],
    }
}

#[cfg(test)]
#[path = "remind_tests.rs"]
mod tests;
