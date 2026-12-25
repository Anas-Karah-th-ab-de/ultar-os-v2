//! The window's state and what the person does. The calendar service keeps the events; every
//! change goes there and comes back as `calendar.changed`. Removing asks nothing beforehand – it
//! can be undone for a while afterwards; only for a series the window asks which one is meant.

use crate::days::{shift, Month, GRID};
use crate::form::{Fault, Form};
use crate::port::{Answer, Ask, Port};
use crate::sheet::{Editing, File, Sheet};
use crate::view::{Nodes, Target};
use std::time::Duration;
use ultar_bus::messages::calendar::{
    CalendarOutcome, Date, Entry, ImportReply, Occurrence, Put, Range, RangeReply, Skip,
    MAX_RANGE_DAYS,
};
use ultar_i18n::calendar::WeekStart;
use ultar_ical::read::read;
use ultar_ical::write::{file_name, write};
use ultar_ical::zone::Zone;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::widgets::{Label, Toast, Tone};

/// The toast that says what happened.
const SAID: u32 = 1;

/// The moment, as the window counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// Today, where the person is.
    pub today: Date,
    /// Minutes after midnight.
    pub minute: u16,
    /// Seconds since 1970.
    pub unix: i64,
}

impl Now {
    /// `unix` seconds since 1970 for somebody in `here`.
    pub fn at(unix: i64, here: Zone) -> Now {
        let (day, minute) = here.wall(unix);
        Now {
            today: ultar_ical::date_of(day).unwrap_or_default(),
            minute,
            unix,
        }
    }
}

/// Something the program around the window does for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Let the person choose a file to read.
    Choose,
    /// Let the person choose where to keep this text, under this name.
    Save(String, String),
    /// Close the window: what was typed is kept, or the person gave it up.
    Close,
}

/// What an answer of the service was waited for.
#[derive(Debug, Clone, PartialEq)]
enum After {
    /// The event of the form is kept.
    Kept,
    /// An event went; this brings it back.
    Removed(Box<Put>),
    /// It is back.
    Restored,
}

/// What the service said about the days shown.
#[derive(Debug, Default)]
pub struct Heard {
    /// The days from here on.
    pub from: Date,
    /// What takes place; `None`: nothing was heard yet.
    pub reply: Option<RangeReply>,
    /// The service could not be reached.
    pub lost: bool,
}

/// What is under way: questions without an answer, and what follows them.
#[derive(Debug, Default)]
struct Work {
    /// Questions without an answer yet.
    open: usize,
    /// What the answer to the last change was waited for.
    after: Option<After>,
    /// An event asked for by its address is opened once it is there.
    wanted: Option<u64>,
    /// Brings back what was removed last.
    undo: Option<Box<Put>>,
    /// The short message on the screen, whether it offers "Undo".
    said: Option<(Tone, Label, bool)>,
    /// The window closes once the event is kept.
    closing: bool,
    /// What the program around the window has to do.
    effects: Vec<Effect>,
}

/// The calendar window.
pub struct CalendarApp {
    /// The widget tree (the program swaps it into its window).
    pub ui: Ui,
    port: Box<dyn Port>,
    /// Where the person is.
    pub(crate) here: Zone,
    pub(crate) now: Now,
    /// The first day of the week.
    pub(crate) week: WeekStart,
    pub(crate) month: Month,
    pub(crate) day: Date,
    pub(crate) heard: Heard,
    pub(crate) sheet: Option<Sheet>,
    work: Work,
    pub(crate) nodes: Nodes,
    /// The list that scrolls.
    pub(crate) scroll: Option<ultar_ui::ui::NodeId>,
}

impl CalendarApp {
    /// The window of somebody in `here`, on the service behind `port`.
    pub fn new(ui: Ui, port: Box<dyn Port>, here: Zone, now: Now) -> Result<CalendarApp, UiError> {
        let week = ultar_i18n::session::reading().week_start(ui.env().lang);
        let mut app = CalendarApp {
            ui,
            port,
            here,
            now,
            week,
            month: Month::of(now.today),
            day: now.today,
            heard: Heard::default(),
            sheet: None,
            work: Work::default(),
            nodes: Nodes::default(),
            scroll: None,
        };
        app.look();
        app.rebuild()?;
        Ok(app)
    }

    /// What stands above the month.
    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheet.as_ref()
    }

    /// The day shown.
    pub fn day(&self) -> Date {
        self.day
    }

    /// The node for `target`.
    pub fn node(&self, target: &Target) -> Option<ultar_ui::ui::NodeId> {
        self.nodes.node(target)
    }

    /// What the program has to do now.
    pub fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.work.effects)
    }

    /// What takes place on the days shown.
    pub(crate) fn events(&self) -> &[Occurrence] {
        self.heard.reply.as_ref().map_or(&[], |r| &r.events)
    }

    /// The first day of the grid.
    pub(crate) fn first(&self) -> Date {
        let grid = self.month.grid(self.week);
        grid.first().copied().unwrap_or(self.month.first())
    }

    fn ask(&mut self, ask: Ask) {
        self.work.open += 1;
        self.port.ask(ask);
    }

    /// How long the window may wait for something to happen: an answer comes soon, and the
    /// clock goes on without one.
    pub fn wait(&self) -> Duration {
        Duration::from_millis(if self.work.open > 0 { 40 } else { 500 })
    }

    /// Asks what takes place from the first day of the grid on.
    fn look(&mut self) {
        let from = self.first();
        self.ask(Ask::Range(Range {
            from,
            days: MAX_RANGE_DAYS,
        }));
    }

    /// Shows `day` and its month.
    pub fn show(&mut self, day: Date) -> Result<(), UiError> {
        let month = Month::of(day);
        self.day = day;
        if month != self.month {
            self.month = month;
            self.look();
        }
        self.rebuild()
    }

    /// The clock went on; a new day is another "today".
    pub fn tick(&mut self, now: Now) -> Result<(), UiError> {
        let old = std::mem::replace(&mut self.now, now);
        if old.today == now.today {
            return Ok(());
        }
        if self.day == old.today {
            return self.show(now.today);
        }
        self.rebuild()
    }

    /// An address the person opened: an event of the shell's sheet.
    pub fn open(&mut self, uri: &str) {
        let id = uri
            .strip_prefix("calendar://event/")
            .and_then(|id| id.parse().ok());
        if let Some(id) = id {
            self.work.wanted = Some(id);
            self.ask(Ask::Event(id));
        }
    }

    /// The person chose the file `name` with `data` in it; `None`: it could not be read.
    pub fn file(&mut self, name: &str, data: Option<&[u8]>) -> Result<(), UiError> {
        let untitled = self.ui.translator().t("calendar.untitled").into_owned();
        let found = data.and_then(|d| read(d, self.here, &untitled));
        self.sheet = Some(Sheet::File(File {
            name: name.to_owned(),
            found,
        }));
        self.rebuild()
    }

    /// A file was written, or not.
    pub fn saved(&mut self, done: bool) -> Result<(), UiError> {
        match done {
            true => self.say(Tone::Success, Label::key("calendar.saved_file"), false),
            false => self.say(Tone::Danger, Label::key("calendar.error.file"), false),
        }
    }

    fn say(&mut self, tone: Tone, words: Label, undo: bool) -> Result<(), UiError> {
        self.work.said = Some((tone, words, undo));
        self.show_said()
    }

    /// Shows the short message, also after the tree was built anew.
    pub(crate) fn show_said(&mut self) -> Result<(), UiError> {
        let Some((tone, words, undo)) = self.work.said.clone() else {
            return Ok(());
        };
        let mut toast = Toast::new(SAID, tone, words);
        if undo {
            toast = toast.action(Label::key("calendar.undo"));
        }
        self.ui.show_toast(toast)
    }

    /// Takes what the service answered since the last look.
    pub fn poll(&mut self) -> Result<(), UiError> {
        while let Some(answer) = self.port.answer() {
            if answer != Answer::Changed {
                self.work.open = self.work.open.saturating_sub(1);
            }
            self.heard(answer)?;
        }
        Ok(())
    }

    fn heard(&mut self, answer: Answer) -> Result<(), UiError> {
        match answer {
            // an answer for days no longer shown
            Answer::Range(from, _) if from != self.first() => return Ok(()),
            Answer::Range(from, reply) => {
                self.heard.from = from;
                self.heard.lost = reply.is_none();
                if reply.is_some() {
                    self.heard.reply = reply;
                }
            }
            Answer::Event(id, event) => return self.event(id, event),
            Answer::Done(outcome) => return self.done(outcome),
            Answer::Imported(reply, went) => return self.imported(reply, went),
            Answer::All(events) => {
                let Some(events) = events.filter(|e| !e.is_empty()) else {
                    return self.say(Tone::Info, Label::key("calendar.nothing"), false);
                };
                let text = write(&events, self.here, self.now.unix);
                let name = self.ui.translator().t("app.calendar.name").into_owned();
                self.work
                    .effects
                    .push(Effect::Save(file_name(&name, self.now.today), text));
                return Ok(());
            }
            Answer::Changed => {
                self.look();
                return Ok(());
            }
        }
        self.rebuild()
    }

    /// The event `id` came: into its sheet, or as the one an address asked for.
    fn event(&mut self, id: u64, event: Option<Entry>) -> Result<(), UiError> {
        if self.work.wanted == Some(id) {
            self.work.wanted = None;
            let Some(event) = event else {
                return self.say(Tone::Info, Label::key("calendar.error.gone"), false);
            };
            // the next occurrence from today on, else the first one
            let here = ultar_ical::occurrences(&event, self.now.today, 366, self.here);
            let first = || ultar_ical::occurrences(&event, event.date, 2, self.here);
            let Some(when) = here.first().copied().or_else(|| first().first().copied()) else {
                return Ok(());
            };
            let one = Occurrence {
                id,
                own: when.own,
                date: when.date,
                start_minute: when.start_minute,
                duration_minutes: event.duration_minutes,
                all_day: event.all_day,
                series: !event.rule.is_empty(),
                title: event.title.clone(),
                place: event.place.clone(),
            };
            self.sheet = Some(Sheet::Event(one, Some(Box::new(event))));
            return self.show(when.date);
        }
        if let Some(Sheet::Event(one, shown)) = &mut self.sheet {
            if one.id == id {
                if event.is_none() {
                    self.sheet = None;
                    self.say(Tone::Info, Label::key("calendar.error.gone"), false)?;
                } else {
                    *shown = event.map(Box::new);
                }
                return self.rebuild();
            }
        }
        Ok(())
    }

    /// How a change went.
    fn done(&mut self, outcome: CalendarOutcome) -> Result<(), UiError> {
        let after = self.work.after.take();
        let closing = std::mem::take(&mut self.work.closing);
        let kept = matches!(outcome, CalendarOutcome::Done(_));
        if !kept {
            let key = match outcome {
                CalendarOutcome::Invalid => Fault::Other.key(),
                CalendarOutcome::Unknown => "calendar.error.gone",
                _ => "calendar.error.unavailable",
            };
            if let Some(Sheet::Form(editing)) = &mut self.sheet {
                editing.sent = false;
            }
            self.say(Tone::Danger, Label::key(key), false)?;
            return self.rebuild();
        }
        match after {
            Some(After::Kept) => {
                if matches!(self.sheet, Some(Sheet::Form(_))) {
                    self.sheet = None;
                }
                if closing {
                    self.work.effects.push(Effect::Close);
                }
            }
            Some(After::Removed(back)) => {
                self.work.undo = Some(back);
                self.say(Tone::Success, Label::key("calendar.removed"), true)?;
            }
            Some(After::Restored) | None => {}
        }
        self.look();
        self.rebuild()
    }

    fn imported(&mut self, reply: ImportReply, went: u16) -> Result<(), UiError> {
        if reply.unavailable {
            return self.say(
                Tone::Danger,
                Label::key("calendar.error.unavailable"),
                false,
            );
        }
        let count = i64::from(reply.added) + i64::from(reply.changed) + i64::from(went);
        let words = Label::key_count("calendar.imported", "count", count);
        self.say(Tone::Success, words, false)?;
        self.look();
        Ok(())
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, actions: Vec<Action>) -> Result<(), UiError> {
        for action in actions {
            match action.kind {
                ActionKind::ToastAction(SAID) => {
                    self.work.said = None;
                    if let Some(put) = self.work.undo.take() {
                        self.change(Ask::Put(put), After::Restored);
                    }
                }
                ActionKind::ToastClosed(SAID) => {
                    (self.work.said, self.work.undo) = (None, None);
                }
                ActionKind::Closed if self.nodes.dialog == Some(action.node) => {
                    self.sheet = match self.sheet.take() {
                        Some(Sheet::Leave(editing)) => Some(Sheet::Form(editing)),
                        _ => None,
                    };
                    self.rebuild()?;
                }
                kind => {
                    if let Some(target) = self.nodes.target(action.node) {
                        self.act(target, action.node, &kind)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn act(
        &mut self,
        target: Target,
        node: ultar_ui::ui::NodeId,
        kind: &ActionKind,
    ) -> Result<(), UiError> {
        match (target, kind) {
            (Target::Days, ActionKind::Selected(i)) if *i < GRID => {
                match shift(self.first(), *i as i64) {
                    Some(day) => self.show(day),
                    None => Ok(()),
                }
            }
            (Target::More, ActionKind::MenuChosen(item)) => {
                match *item {
                    crate::view::MENU_READ => self.work.effects.push(Effect::Choose),
                    _ => self.ask(Ask::All),
                }
                Ok(())
            }
            (Target::Form(field), kind) => self.field(field, node, kind),
            (target, ActionKind::Activated) => self.press(target),
            _ => Ok(()),
        }
    }

    fn press(&mut self, target: Target) -> Result<(), UiError> {
        match target {
            Target::Prev | Target::Next => {
                let by = if target == Target::Prev { -1 } else { 1 };
                let Some(month) = self.month.step(by) else {
                    return Ok(());
                };
                // today in its month, else the first day
                let today = Month::of(self.now.today) == month;
                let day = if today { self.now.today } else { month.first() };
                return self.show(day);
            }
            Target::Today => return self.show(self.now.today),
            Target::New => {
                let today = (self.day == self.now.today).then_some(self.now.minute);
                let form = Form::new(self.day, today, self.here);
                self.sheet = Some(Sheet::Form(Box::new(Editing::new(form))));
            }
            Target::Event(i) => {
                let Some(one) = self.events().get(i).cloned() else {
                    return Ok(());
                };
                self.ask(Ask::Event(one.id));
                self.sheet = Some(Sheet::Event(one, None));
            }
            Target::Edit | Target::Remove | Target::Export => self.with_event(target),
            Target::Back | Target::Discard | Target::KeepAndClose => self.leave(target),
            Target::One | Target::Whole => self.which(target == Target::One),
            Target::More => return self.more_menu(),
            Target::Take => self.take(),
            Target::Cancel => self.sheet = None,
            _ => return Ok(()),
        }
        self.rebuild()
    }

    /// The person closes the window: `true` when nothing typed is lost with it; else it asks.
    pub fn may_close(&mut self) -> Result<bool, UiError> {
        match self.sheet.take() {
            Some(Sheet::Form(editing)) if editing.changed() => {
                self.sheet = Some(Sheet::Leave(editing));
                self.rebuild()?;
                Ok(false)
            }
            sheet => {
                let asks = matches!(sheet, Some(Sheet::Leave(_)));
                self.sheet = sheet;
                Ok(!asks)
            }
        }
    }

    /// The answer to that question.
    fn leave(&mut self, target: Target) {
        let Some(Sheet::Leave(editing)) = self.sheet.take() else {
            return;
        };
        if target == Target::Discard {
            self.work.effects.push(Effect::Close);
            return;
        }
        self.sheet = Some(Sheet::Form(editing));
        if target == Target::KeepAndClose {
            self.keep();
            self.work.closing = matches!(&self.sheet, Some(Sheet::Form(e)) if e.sent);
        }
    }

    /// The buttons of an event.
    fn with_event(&mut self, target: Target) {
        let Some(Sheet::Event(one, Some(event))) = self.sheet.clone() else {
            return;
        };
        if target == Target::Export {
            let text = write(std::slice::from_ref(&*event), self.here, self.now.unix);
            let name = file_name(&event.title, one.date);
            self.work.effects.push(Effect::Save(name, text));
            return;
        }
        let edit = target == Target::Edit;
        self.sheet = Some(Sheet::Which(edit, one, event));
        let Some(Sheet::Which(_, one, _)) = &self.sheet else {
            return;
        };
        if !one.series {
            self.which(false);
        }
    }

    /// One occurrence is meant, or the whole event.
    fn which(&mut self, single: bool) {
        let Some(Sheet::Which(edit, one, event)) = self.sheet.take() else {
            return;
        };
        if edit {
            let form = if single {
                Form::instead(one.id, *event, &one, self.here)
            } else {
                Form::of(Some(one.id), *event, self.here)
            };
            self.sheet = Some(Sheet::Form(Box::new(Editing::new(form))));
            return;
        }
        let back = Put {
            id: single.then_some(one.id),
            instead_of: None,
            event: *event,
        };
        let ask = match single {
            true => Ask::Skip(Skip {
                id: one.id,
                own: one.own,
            }),
            false => Ask::Remove(one.id),
        };
        self.change(ask, After::Removed(Box::new(back)));
    }

    fn change(&mut self, ask: Ask, after: After) {
        self.work.after = Some(after);
        self.ask(ask);
    }

    /// Takes what the file holds into the calendar.
    fn take(&mut self) {
        let Some(Sheet::File(file)) = self.sheet.take() else {
            return;
        };
        if let Some(found) = file.found {
            self.ask(Ask::Import(found.events, found.cancelled));
        }
    }

    /// Sends the form to the service, or says what is wrong in it.
    pub(crate) fn keep(&mut self) {
        let Some(Sheet::Form(editing)) = &mut self.sheet else {
            return;
        };
        match editing.form.put() {
            Ok(put) => {
                editing.fault = None;
                editing.sent = true;
                self.change(Ask::Put(Box::new(put)), After::Kept);
            }
            Err(fault) => editing.fault = Some(fault),
        }
    }
}
