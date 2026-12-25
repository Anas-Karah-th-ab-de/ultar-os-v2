//! The calendar service as the window sees it: questions go out, answers come later, so the
//! window never waits – the first question wakes the service. On a device over the bus, on a
//! thread of its own; in tests a stand-in.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::calendar::{
    All, CalendarOutcome, Changed, Date, Entry, Get, Import, ImportReply, Put, Range, RangeReply,
    Remove, Skip, MAX_BATCH,
};
use ultar_bus::{Client, ClientOptions};
use ultar_ical::part;

/// How long one answer may take (the service may have to start first).
const WAIT: Duration = Duration::from_secs(20);
/// How long to wait before the bus is tried again.
const AGAIN: Duration = Duration::from_secs(2);

/// A question to the calendar service.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// What takes place in these days.
    Range(Range),
    /// The event with this id.
    Event(u64),
    /// Keep an event.
    Put(Box<Put>),
    /// Leave out one occurrence.
    Skip(Skip),
    /// Remove an event.
    Remove(u64),
    /// Take these events; those called off, by their ids elsewhere, go.
    Import(Vec<Entry>, Vec<String>),
    /// Every event, to write them into a file.
    All,
}

/// An answer of the calendar service; `None` inside: it could not be reached.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// To [`Ask::Range`], with its first day.
    Range(Date, Option<RangeReply>),
    /// To [`Ask::Event`].
    Event(u64, Option<Entry>),
    /// To [`Ask::Put`], [`Ask::Skip`] and [`Ask::Remove`].
    Done(CalendarOutcome),
    /// To [`Ask::Import`]: what came of it, and how many went.
    Imported(ImportReply, u16),
    /// To [`Ask::All`].
    All(Option<Vec<Entry>>),
    /// The events changed, here or elsewhere.
    Changed,
}

/// The way to the calendar service.
pub trait Port {
    /// Asks.
    fn ask(&mut self, ask: Ask);
    /// The next answer that came.
    fn answer(&mut self) -> Option<Answer>;
}

/// The calendar service over the bus.
pub struct BusPort {
    questions: Sender<Ask>,
    answers: Receiver<Answer>,
}

impl BusPort {
    /// The service behind the bus at `path`, for the app `name`.
    pub fn new(path: PathBuf, name: &'static str) -> BusPort {
        let (questions, asked) = channel();
        let (said, answers) = channel();
        let thread = std::thread::Builder::new().name("calendar-bus".into());
        // without a thread nothing answers: the window says that the calendar is not there
        let _ = thread.spawn(move || serve(&path, name, &asked, &said));
        BusPort { questions, answers }
    }
}

impl Port for BusPort {
    fn ask(&mut self, ask: Ask) {
        let _ = self.questions.send(ask);
    }

    fn answer(&mut self) -> Option<Answer> {
        self.answers.try_recv().ok()
    }
}

fn connect(path: &std::path::Path, name: &str, said: &Sender<Answer>) -> Option<Client> {
    let bus = Client::connect(path, ClientOptions::named(name)).ok()?;
    if let Ok(changes) = bus.subscribe::<Changed>() {
        let said = said.clone();
        let thread = std::thread::Builder::new().name("calendar-changes".into());
        let _ = thread.spawn(
            move || {
                while changes.recv().is_ok() && said.send(Answer::Changed).is_ok() {}
            },
        );
    }
    Some(bus)
}

fn serve(path: &std::path::Path, name: &str, asked: &Receiver<Ask>, said: &Sender<Answer>) {
    let mut bus = connect(path, name, said);
    while let Ok(ask) = asked.recv() {
        if bus.is_none() {
            std::thread::sleep(AGAIN);
            bus = connect(path, name, said);
        }
        let answer = match &bus {
            Some(bus) => over(bus, ask),
            None => unreachable(ask),
        };
        if said.send(answer).is_err() {
            return;
        }
    }
}

/// What a question gets when nobody answers.
pub fn unreachable(ask: Ask) -> Answer {
    match ask {
        Ask::Range(r) => Answer::Range(r.from, None),
        Ask::Event(id) => Answer::Event(id, None),
        Ask::Put(_) | Ask::Skip(_) | Ask::Remove(_) => Answer::Done(CalendarOutcome::Unavailable),
        Ask::Import(..) => {
            let none = ImportReply {
                unavailable: true,
                ..ImportReply::default()
            };
            Answer::Imported(none, 0)
        }
        Ask::All => Answer::All(None),
    }
}

fn over(bus: &Client, ask: Ask) -> Answer {
    let done = |outcome: Option<CalendarOutcome>| {
        Answer::Done(outcome.unwrap_or(CalendarOutcome::Unavailable))
    };
    match ask {
        Ask::Range(r) => Answer::Range(r.from, bus.call(&r, WAIT).ok()),
        Ask::Event(id) => {
            let reply = bus.call(&Get { id }, WAIT).ok();
            Answer::Event(id, reply.and_then(|r| r.event))
        }
        Ask::Put(put) => done(bus.call(&*put, WAIT).ok().map(|r| r.outcome)),
        Ask::Skip(skip) => done(bus.call(&skip, WAIT).ok().map(|r| r.outcome)),
        Ask::Remove(id) => done(bus.call(&Remove { id }, WAIT).ok().map(|r| r.outcome)),
        Ask::Import(events, gone) => import(bus, events, &gone),
        Ask::All => Answer::All(all(bus).map(|a| a.into_iter().map(|(_, e)| e).collect())),
    }
}

/// Every event with its id, page by page.
fn all(bus: &Client) -> Option<Vec<(u64, Entry)>> {
    let mut out: Vec<(u64, Entry)> = Vec::new();
    loop {
        let after = out.last().map_or(0, |(id, _)| *id);
        let page = bus.call(&All { after }, WAIT).ok()?;
        let more = page.more && !page.events.is_empty();
        out.extend(page.events);
        if !more {
            return Some(out);
        }
    }
}

fn import(bus: &Client, events: Vec<Entry>, gone: &[String]) -> Answer {
    let mut sum = ImportReply::default();
    for some in events.chunks(MAX_BATCH) {
        let import = Import {
            events: some.to_vec(),
        };
        let Ok(reply) = bus.call(&import, WAIT) else {
            sum.unavailable = true;
            break;
        };
        sum.added += reply.added;
        sum.changed += reply.changed;
        sum.refused += reply.refused;
        sum.unavailable |= reply.unavailable;
    }
    let mut went = 0;
    let known = if gone.is_empty() { None } else { all(bus) };
    for call in known.iter().flat_map(|known| called_off(known, gone)) {
        let outcome = match call {
            Ask::Remove(id) => bus.call(&Remove { id }, WAIT).ok(),
            Ask::Skip(skip) => bus.call(&skip, WAIT).ok(),
            _ => None,
        };
        if outcome.is_some_and(|r| matches!(r.outcome, CalendarOutcome::Done(_))) {
            went += 1;
        }
    }
    Answer::Imported(sum, went)
}

/// What to do with the events the sender called off: remove those that are here, and leave
/// out the day of a series that is.
pub fn called_off(known: &[(u64, Entry)], gone: &[String]) -> Vec<Ask> {
    let id = |uid: &str| known.iter().find(|(_, e)| e.uid == uid).map(|(id, _)| *id);
    let mut out = Vec::new();
    for uid in gone {
        if let Some(id) = id(uid) {
            out.push(Ask::Remove(id));
        }
        let series = part(uid).and_then(|(series, own)| Some((id(series)?, own)));
        if let Some((id, own)) = series {
            out.push(Ask::Skip(Skip { id, own }));
        }
    }
    out
}
