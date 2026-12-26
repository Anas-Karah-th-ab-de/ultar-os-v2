//! What the window's tests share: a calendar service in memory, the window on it, presses and
//! typing, and what is shown (texts cut off or over each other, keys without a translation,
//! with `ULTAR_TAFELN=<dir>` a picture).
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use ultar_bus::messages::calendar::{
    CalendarOutcome, Date, Entry, ImportReply, Occurrence, Put, Range, RangeReply,
};
use ultar_calendar::fields::Field;
use ultar_calendar::port::{called_off, unreachable, Answer, Ask, Port};
use ultar_calendar::view::Target;
use ultar_calendar::{i18n, CalendarApp, Now};
use ultar_i18n::Lang;
use ultar_ical::zone::Zone;
use ultar_ui::audit;
use ultar_ui::event::{Action, ActionKind, Event};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

pub const WIDE: Size = Size::new(1060.0, 720.0);
pub const PHONE: Size = Size::new(390.0, 780.0);

pub const fn on(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

/// Tuesday, 5 January 2027, 14:05 in Berlin.
pub const NOW: Now = Now {
    today: on(2027, 1, 5),
    minute: 14 * 60 + 5,
    unix: 1_799_154_300,
};

pub fn berlin() -> Zone {
    Zone::named("Europe/Berlin").unwrap()
}

/// The calendar service, in memory.
#[derive(Default)]
pub struct Book {
    pub events: BTreeMap<u64, Entry>,
    last: u64,
    pub answers: VecDeque<Answer>,
    /// Nobody answers.
    pub down: bool,
}

impl Book {
    pub fn add(&mut self, event: Entry) -> u64 {
        self.last += 1;
        self.events.insert(self.last, event);
        self.last
    }

    fn range(&self, r: Range) -> RangeReply {
        let mut events = Vec::new();
        for (id, e) in &self.events {
            for w in ultar_ical::occurrences(e, r.from, r.days.into(), berlin()) {
                events.push(Occurrence {
                    id: *id,
                    own: w.own,
                    date: w.date,
                    start_minute: w.start_minute,
                    duration_minutes: e.duration_minutes,
                    all_day: e.all_day,
                    series: !e.rule.is_empty(),
                    title: e.title.clone(),
                    place: e.place.clone(),
                });
            }
        }
        events.sort_by_key(|o| (o.date, o.start_minute));
        RangeReply {
            events,
            more: false,
        }
    }

    fn put(&mut self, put: Put) -> CalendarOutcome {
        if !ultar_ical::check(&put.event) {
            return CalendarOutcome::Invalid;
        }
        if let Some((id, own)) = put.instead_of {
            let Some(series) = self.events.get_mut(&id) else {
                return CalendarOutcome::Unknown;
            };
            series.skipped.push(own);
        }
        match put.id {
            Some(id) if !self.events.contains_key(&id) => CalendarOutcome::Unknown,
            Some(id) => {
                self.events.insert(id, put.event);
                CalendarOutcome::Done(id)
            }
            None => CalendarOutcome::Done(self.add(put.event)),
        }
    }

    fn answer(&mut self, ask: Ask) -> Answer {
        if self.down {
            return unreachable(ask);
        }
        match ask {
            Ask::Range(r) => Answer::Range(r.from, Some(self.range(r))),
            Ask::Event(id) => Answer::Event(id, self.events.get(&id).cloned()),
            Ask::Put(put) => Answer::Done(self.put(*put)),
            Ask::Skip(skip) => {
                if let Some(e) = self.events.get_mut(&skip.id) {
                    e.skipped.push(skip.own);
                }
                Answer::Done(CalendarOutcome::Done(skip.id))
            }
            Ask::Remove(id) => match self.events.remove(&id) {
                Some(_) => Answer::Done(CalendarOutcome::Done(id)),
                None => Answer::Done(CalendarOutcome::Unknown),
            },
            Ask::Import(events, gone) => {
                let known: Vec<_> = self.events.iter().map(|(i, e)| (*i, e.clone())).collect();
                let went = called_off(&known, &gone);
                let count = went.len() as u16;
                went.into_iter().for_each(|ask| drop(self.answer(ask)));
                let added = events.len() as u16;
                for event in events {
                    self.add(event);
                }
                let reply = ImportReply {
                    added,
                    ..ImportReply::default()
                };
                Answer::Imported(reply, count)
            }
            Ask::All => Answer::All(Some(self.events.values().cloned().collect())),
        }
    }
}

/// The service, shared with the test.
struct Shared(Rc<RefCell<Book>>);

impl Port for Shared {
    fn ask(&mut self, ask: Ask) {
        let mut book = self.0.borrow_mut();
        let answer = book.answer(ask);
        book.answers.push_back(answer);
    }

    fn answer(&mut self) -> Option<Answer> {
        self.0.borrow_mut().answers.pop_front()
    }
}

pub type Books = Rc<RefCell<Book>>;

/// The window in `lang` on `books`, with what it asked at its start answered.
pub fn open_on(lang: Lang, size: Size, theme: ThemeKind, books: &Books) -> CalendarApp {
    let mode = if size.w < 600.0 {
        InputMode::Touch
    } else {
        InputMode::Pointer
    };
    let ui = Ui::new(
        PaintEnv::new(lang, theme),
        mode,
        size,
        i18n::translator(lang),
    )
    .unwrap();
    let port = Box::new(Shared(books.clone()));
    let mut app = CalendarApp::new(ui, port, berlin(), NOW).unwrap();
    app.poll().unwrap();
    app
}

pub fn open(lang: Lang, size: Size, books: &Books) -> CalendarApp {
    open_on(lang, size, ThemeKind::Dark, books)
}

pub fn act(app: &mut CalendarApp, target: Target, kind: ActionKind) {
    let node = app.node(&target).unwrap_or_else(|| panic!("{target:?}"));
    app.actions(vec![Action { node, kind }]).unwrap();
    app.poll().unwrap();
}

pub fn press(app: &mut CalendarApp, target: Target) {
    act(app, target, ActionKind::Activated);
}

/// Types `text` into the field, letter by letter as the person does.
pub fn type_in(app: &mut CalendarApp, target: Target, text: &str) {
    for (end, c) in text.char_indices() {
        let node = app.node(&target).unwrap_or_else(|| panic!("{target:?}"));
        app.ui.set_text(node, &text[..end + c.len_utf8()]).unwrap();
        act(app, target, ActionKind::TextChanged);
    }
}

/// Every text of the window: what is drawn, and the names a reader is told.
pub fn said(app: &mut CalendarApp) -> Vec<String> {
    app.ui.layout();
    let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui).unwrap());
    let names: Vec<_> = app
        .ui
        .a11y_tree()
        .into_iter()
        .filter_map(|n| n.name)
        .collect();
    let tr = app.ui.translator();
    let names = names.iter().map(|n| n.resolve(tr).into_owned());
    let all = names.chain(drawn.texts.iter().map(|t| t.text.clone()));
    // (names a person gave stand between marks of the writing direction)
    let mark = |c: char| matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}');
    all.map(|t| t.replace(mark, "")).collect()
}

/// Whether `text` stands somewhere; what does is printed when it does not.
pub fn says(app: &mut CalendarApp, text: &str) -> bool {
    let said = said(app);
    let there = said.iter().any(|t| t.contains(text));
    if !there {
        eprintln!("no {text:?} in {said:#?}");
    }
    there
}

/// Draws the window and says what is wrong with it: a text cut off or over another one, a key
/// without a translation. With `ULTAR_TAFELN=<dir>` it is kept there as `name`.
pub fn look(app: &mut CalendarApp, name: &str) -> Vec<String> {
    app.ui.layout();
    let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui).unwrap());
    if let Some(dir) = std::env::var_os("ULTAR_TAFELN") {
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas)
            .encode_png()
            .unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        ultar_ui::snapshot::write_atomic(&path, &png).unwrap();
    }
    let problems = audit::problems(&drawn);
    let mut wrong: Vec<String> = problems.iter().map(|p| format!("{name}: {p}")).collect();
    let keys = ["calendar.", "app.calendar", "cal.", "ui."];
    let bare = |t: &String| keys.iter().any(|k| t.starts_with(k));
    wrong.extend(
        said(app)
            .into_iter()
            .filter(bare)
            .map(|t| format!("{name}: {t}")),
    );
    wrong
}

pub fn event(title: &str, date: Date, start_minute: u16, duration_minutes: u32) -> Entry {
    Entry {
        title: title.into(),
        date,
        start_minute,
        duration_minutes,
        zone: "Europe/Berlin".into(),
        ..Entry::default()
    }
}

/// A field of the form.
pub const fn field(field: Field) -> Target {
    Target::Form(field)
}

/// Gives the window `events`, as it gets them from the person.
pub fn happens(app: &mut CalendarApp, events: &[Event]) {
    for event in events {
        let actions = app.ui.handle(*event).actions;
        app.actions(actions).unwrap();
        app.poll().unwrap();
    }
}
