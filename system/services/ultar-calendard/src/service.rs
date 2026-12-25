//! The bus side of the calendar service.

use crate::book::Book;
use crate::remind::{self, Reminders};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::calendar::{
    Add, All, AllReply, CalendarOutcome, CalendarReply, Changed, Day, DayReply, Edit, Get,
    GetReply, Import, ImportReply, Put, Range, RangeReply, Remove, Skip, SERVICE,
};
use ultar_bus::messages::notify::Post;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{self, SettingValue};
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_ical::zone::Zone;
use ultar_service::log::{Level, Record};
use ultar_svckit::store::{self, StoreError};
use ultar_svckit::{Bus, Service};

/// Longest account name used as a file name.
const MAX_NAME: usize = 32;
/// A person's files: the book, up to when reminders were given, the book of the version before.
const KINDS: [&str; 3] = ["events", "given", "cal"];
/// The setting of the person's time zone.
const ZONE: &str = "datetime.timezone.name";
/// How long another service may take to answer.
const WAIT: Duration = Duration::from_secs(2);
/// How often one is asked again that does not answer (it may be starting).
const TRIES: usize = 10;
/// How often the reminders are looked at while the service runs.
const EVERY: Duration = Duration::from_secs(20);

/// The calendar service.
pub struct CalendarService {
    dir: PathBuf,
    user: Option<String>,
    /// The book of `user`; `Err` while its file is damaged or unreadable.
    book: Result<Book, ()>,
    /// The person's time zone.
    here: Zone,
    reminders: Reminders,
}

/// An account name that is safe as a file name.
pub fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs() as i64)
}

/// An id for an event that no other calendar in the world gives.
fn new_uid() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        // without random numbers: the time to the nanosecond
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        bytes = time.as_nanos().to_be_bytes();
    }
    let word: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{word}@ultar")
}

/// The zone the setting names; the system's default when it names none.
fn zone_of(value: Option<&SettingValue>) -> Zone {
    let named = match value {
        Some(SettingValue::Text(name)) => Zone::named(name),
        _ => None,
    };
    let named = named.or_else(|| Zone::named(ultar_i18n::tz::DEFAULT));
    named.unwrap_or(Zone::UTC)
}

fn answer<C: Call>(request: IncomingRequest, make: impl FnOnce(C) -> C::Reply) {
    let _ = match request.decode::<C>() {
        Ok(call) => request.reply(&make(call)),
        Err(_) => request.fail(ErrorCode::BadPayload),
    };
}

impl CalendarService {
    /// Books are kept below `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            user: None,
            book: Ok(Book::default()),
            here: zone_of(None),
            reminders: Reminders::since(now()),
        }
    }

    fn path(&self, user: &str, kind: &str) -> PathBuf {
        self.dir.join(format!("{user}.{kind}"))
    }

    /// The book of `user`: the file, else the one of the version before.
    fn load(&self, user: &str) -> Result<Book, ()> {
        match store::load::<Book>(&self.path(user, "events")) {
            Ok(book) if book.is_valid() => return Ok(book),
            Err(StoreError::Missing) => {}
            _ => return Err(()),
        }
        let old = match store::load::<crate::old::Book>(&self.path(user, "cal")) {
            Ok(old) => old,
            Err(StoreError::Missing) => return Ok(Book::default()),
            Err(_) => return Err(()),
        };
        let book = Book::from_old(old, new_uid).ok_or(())?;
        // the ids other calendars know its events by stay the same from now on
        let _ = store::save(&self.path(user, "events"), &book);
        Ok(book)
    }

    fn switch_to(&mut self, user: Option<String>, bus: &Bus<'_, Self>) {
        let user = user.filter(|u| safe_name(u));
        if user == self.user {
            return;
        }
        self.learn(bus);
        self.book = match &user {
            None => Ok(Book::default()),
            Some(name) => self.load(name),
        };
        if self.book.is_err() {
            bus.log(Record::new(Level::Error, "calendard.book_damaged"));
        }
        self.reminders = Reminders::since(now());
        if let Some(name) = &user {
            match store::load::<i64>(&self.path(name, "given")) {
                Ok(given) => self.reminders = Reminders::since(given),
                Err(_) => self.keep_given(name),
            }
        }
        self.user = user;
        self.remind(bus);
        bus.publish(&Changed {});
    }

    /// Up to when reminders were given, kept for the next start; without it one could come
    /// twice, which is no reason to refuse a change.
    fn keep_given(&self, user: &str) {
        let _ = store::save(&self.path(user, "given"), &self.reminders.given);
    }

    /// Asks for the person's time zone; while the settings service does not answer the old
    /// one holds.
    fn learn(&mut self, bus: &Bus<'_, Self>) {
        let get = settings::Get { key: ZONE.into() };
        if let Ok(reply) = bus.call(&get, WAIT) {
            self.here = zone_of(reply.value.as_ref());
            return;
        }
        bus.later(move |client| {
            let mut reply = None;
            for _ in 0..TRIES {
                std::thread::sleep(WAIT);
                reply = client.call(&get, WAIT).ok();
                if reply.is_some() {
                    break;
                }
            }
            Box::new(move |s: &mut Self, bus: &Bus<'_, Self>| {
                if let Some(reply) = reply {
                    s.zone_is(zone_of(reply.value.as_ref()), bus);
                }
            })
        });
    }

    fn zone_is(&mut self, here: Zone, bus: &Bus<'_, Self>) {
        if here == self.here {
            return;
        }
        self.here = here;
        if let Ok(book) = &self.book {
            self.reminders.look(book, now(), here);
        }
        // every day has other events now
        bus.publish(&Changed {});
    }

    /// Gives the reminders that are due.
    fn remind(&mut self, bus: &Bus<'_, Self>) {
        let (Some(user), Ok(book)) = (self.user.clone(), &self.book) else {
            return;
        };
        let now = now();
        let due = self.reminders.take(book, now, self.here);
        if due.is_empty() {
            return;
        }
        self.keep_given(&user);
        let posts: Vec<Post> = due
            .iter()
            .map(|d| remind::post(d, now, self.here))
            .collect();
        bus.later(move |client| {
            for post in posts {
                for _ in 0..TRIES {
                    if client.call(&post, WAIT).is_ok() {
                        break;
                    }
                    std::thread::sleep(WAIT);
                }
            }
            Box::new(|_: &mut Self, _: &Bus<'_, Self>| {})
        });
    }

    /// Changes the book and keeps it; what `edit` gives is kept only if `kept` says so.
    fn change<R>(
        &mut self,
        bus: &Bus<'_, Self>,
        edit: impl FnOnce(&mut Book, Zone) -> R,
        kept: impl FnOnce(&R) -> bool,
    ) -> Result<R, CalendarOutcome> {
        self.remind(bus);
        let Some(user) = self.user.clone() else {
            return Err(CalendarOutcome::NoUser);
        };
        let Ok(book) = &self.book else {
            return Err(CalendarOutcome::Unavailable);
        };
        let mut next = book.clone();
        let result = edit(&mut next, self.here);
        if !kept(&result) {
            return Ok(result);
        }
        if store::save(&self.path(&user, "events"), &next).is_err() {
            bus.log(Record::new(Level::Error, "calendard.not_saved"));
            return Err(CalendarOutcome::Unavailable);
        }
        // a reminder whose time passed before its event was written down is none
        let now = now();
        self.reminders.given = self.reminders.given.max(now);
        self.reminders.look(&next, now, self.here);
        self.keep_given(&user);
        self.book = Ok(next);
        bus.publish(&Changed {});
        Ok(result)
    }

    fn single(
        &mut self,
        bus: &Bus<'_, Self>,
        edit: impl FnOnce(&mut Book, Zone) -> CalendarOutcome,
    ) -> CalendarReply {
        let kept = |o: &CalendarOutcome| matches!(o, CalendarOutcome::Done(_));
        CalendarReply {
            outcome: self
                .change(bus, edit, kept)
                .unwrap_or_else(|refused| refused),
        }
    }

    fn import(&mut self, import: Import, bus: &Bus<'_, Self>) -> ImportReply {
        let kept = |r: &ImportReply| r.added + r.changed > 0;
        let taken = self.change(bus, |b, _| b.import(import.events, new_uid), kept);
        taken.unwrap_or(ImportReply {
            unavailable: true,
            ..ImportReply::default()
        })
    }

    /// Reads from the book of the person in front; without one everything is empty.
    fn read<R: Default>(&self, read: impl FnOnce(&Book, Zone) -> R) -> R {
        match (&self.user, &self.book) {
            (Some(_), Ok(book)) => read(book, self.here),
            _ => R::default(),
        }
    }

    fn whole(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            m if m == Range::METHOD => answer(request, |r: Range| -> RangeReply {
                self.read(|b, here| b.range(r.from, r.days, here))
            }),
            m if m == Get::METHOD => answer(request, |g: Get| GetReply {
                event: self.read(|b, _| b.get(g.id)),
            }),
            m if m == All::METHOD => answer(request, |a: All| -> AllReply {
                self.read(|b, _| b.all(a.after))
            }),
            m if m == Put::METHOD => answer(request, |put: Put| {
                self.single(bus, |b, _| b.put(put, new_uid()))
            }),
            m if m == Skip::METHOD => answer(request, |s: Skip| {
                self.single(bus, |b, _| b.skip(s.id, s.own))
            }),
            m if m == Import::METHOD => answer(request, |i: Import| self.import(i, bus)),
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}

impl Service for CalendarService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![
            SessionState::TOPIC,
            settings::Changed::TOPIC,
            RemovedAccounts::TOPIC,
        ]
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(EVERY)
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            m if m == Day::METHOD => answer(request, |d: Day| -> DayReply {
                self.read(|b, here| b.day(d.date, here))
            }),
            m if m == Add::METHOD => answer(request, |add: Add| {
                self.single(bus, |b, _| b.add(add, new_uid()))
            }),
            m if m == Edit::METHOD => answer(request, |edit: Edit| {
                self.single(bus, |b, here| b.edit(edit.id, edit.event, here))
            }),
            m if m == Remove::METHOD => {
                answer(request, |r: Remove| self.single(bus, |b, _| b.remove(r.id)))
            }
            _ => self.whole(request, bus),
        }
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        if let Some(names) = ultar_svckit::person::removed(&event) {
            // (never the person in front: a signed-in account cannot be removed)
            for name in names.iter().filter(|name| safe_name(name)) {
                for kind in KINDS {
                    let _ = std::fs::remove_file(self.path(name, kind));
                }
            }
        } else if let Ok(state) = event.decode::<SessionState>() {
            self.switch_to(state.user, bus);
        } else if let Ok(changed) = event.decode::<settings::Changed>() {
            if changed.key == ZONE {
                self.zone_is(zone_of(Some(&changed.value)), bus);
            }
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.remind(bus);
    }

    /// A reminder within the next hours keeps the service running.
    fn in_use(&self) -> bool {
        self.reminders.waiting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_names_become_file_names() {
        assert!(safe_name("amal") && safe_name("a_b-1"));
        for bad in ["", "-x", "../x", "a/b", "Amal", &"x".repeat(33)] {
            assert!(!safe_name(bad), "{bad}");
        }
    }

    #[test]
    fn an_event_gets_an_id_of_its_own() {
        let (a, b) = (new_uid(), new_uid());
        assert!(a != b && a.len() == 38 && a.ends_with("@ultar"), "{a} {b}");
    }

    #[test]
    fn a_zone_nobody_knows_is_the_default() {
        let text = |t: &str| Some(SettingValue::Text(t.into()));
        assert_eq!(
            zone_of(text("Europe/Berlin").as_ref()).name(),
            "Europe/Berlin"
        );
        for unknown in [None, text("Atlantis/Mitte"), Some(SettingValue::Flag(true))] {
            assert_eq!(zone_of(unknown.as_ref()).name(), "Asia/Damascus");
        }
    }
}
