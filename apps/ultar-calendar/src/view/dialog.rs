//! What stands above the month: one event, the question whether one or all are meant, and what
//! a file holds. The form is in [`super::form`].

use super::{small, Target};
use crate::app::CalendarApp;
use crate::days;
use crate::form::Repeat;
use crate::sheet::{Editing, File, Sheet};
use ultar_bus::messages::calendar::{Date, Entry, Occurrence};
use ultar_i18n::{Arg, Translator};
use ultar_ical::read::Found;
use ultar_ical::{own_zone, DAY};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Dialog, InfoBar, Label, List, ListItem, Scroll, Text, Tone,
};

/// Height of the list of a file's events, and how many it names.
const FILE_LIST: f32 = 60.0 * Space::S4.points();
const FILE_ROWS: usize = 50;

/// The words of a reminder `before` minutes before the start.
pub(crate) fn reminder(before: Option<u32>, all_day: bool, tr: &Translator) -> String {
    let Some(before) = before else {
        return tr.t("calendar.remind.none").into_owned();
    };
    let key = match (all_day, before) {
        (true, 0) => "calendar.remind.day",
        (true, DAY) => "calendar.remind.day_before",
        (true, _) if before % DAY != 0 => "calendar.remind.other",
        (false, 0) => "calendar.remind.start",
        _ if before % (7 * DAY) == 0 => "calendar.remind.weeks",
        _ if before % DAY == 0 => "calendar.remind.days",
        _ if before % 60 == 0 => "calendar.remind.hours",
        _ => "calendar.remind.minutes",
    };
    let count = match key {
        "calendar.remind.weeks" => before / (7 * DAY),
        "calendar.remind.days" => before / DAY,
        "calendar.remind.hours" => before / 60,
        _ => before,
    };
    tr.t_args(key, &[("count", Arg::Int(count.into()))])
}

impl CalendarApp {
    /// Builds and opens the sheet, if one is up.
    pub(super) fn sheet_view(&mut self) -> Result<(), UiError> {
        let Some(sheet) = self.sheet.clone() else {
            return Ok(());
        };
        let dialog = match &sheet {
            Sheet::Event(one, event) => self.event_view(one, event.as_deref())?,
            Sheet::Which(edit, one, _) => self.which_view(*edit, one)?,
            Sheet::File(file) => self.file_view(file)?,
            Sheet::Form(editing) => self.form_view(editing)?,
            Sheet::Leave(editing, _) => self.leave_view(editing)?,
        };
        self.nodes.dialog = Some(dialog);
        self.ui.open_dialog(dialog)
    }

    /// The buttons at the end of a dialog: the last is the main one, "Cancel", "Back" or "Close"
    /// leaves it.
    pub(super) fn ends(
        &mut self,
        dialog: NodeId,
        buttons: Vec<(Button, Target)>,
    ) -> Result<(), UiError> {
        let row = Flex::row().gap(Space::S8).main(MainAlign::End).wrap();
        let row = self.ui.add(dialog, row)?;
        let (mut leaves, mut main) = (None, None);
        for (button, target) in buttons {
            let node = self.button(row, button, target)?;
            if matches!(target, Target::Cancel | Target::Back) {
                leaves = Some(node);
            }
            main = Some(node);
        }
        self.ui.set_cancel_action(dialog, leaves)?;
        self.ui.set_default_action(dialog, main)
    }

    /// One line about an event; what only places it (when, how often) stands back.
    fn fact(&mut self, parent: NodeId, words: Label, back: bool) -> Result<(), UiError> {
        let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let color = if back {
            ColorRole::TextMuted
        } else {
            ColorRole::Text
        };
        self.ui
            .add(parent, Text::new(words).spec(spec).color(color))?;
        Ok(())
    }

    /// `Dienstag, 5. Januar, 10:00–11:30`.
    fn span(&self, one: &Occurrence) -> String {
        let tr = self.ui.translator();
        let first = days::near(one.date, self.now.today, tr);
        let minutes = u32::from(one.start_minute) + one.duration_minutes;
        let later = if one.all_day {
            minutes.saturating_sub(1) / DAY
        } else {
            minutes / DAY
        };
        let last = ultar_ical::later(one.date, later).unwrap_or(one.date);
        let words = |key: &str, args: &[&str]| {
            let names = ["day", "from", "to", "last"];
            let args: Vec<_> = names
                .iter()
                .zip(args)
                .map(|(n, a)| (*n, Arg::Str(a)))
                .collect();
            tr.t_args(key, &args)
        };
        let from = days::time(one.start_minute, tr);
        let to = days::time((minutes % DAY) as u16, tr);
        let end = days::near(last, self.now.today, tr);
        match (one.all_day, last == one.date) {
            (true, true) => words("calendar.span.whole", &[&first]),
            (true, false) => words("calendar.span.days", &[&first, "", "", &end]),
            (false, _) if one.duration_minutes == 0 => words("calendar.span.at", &[&first, &from]),
            (false, true) => words("calendar.span.day", &[&first, &from, &to]),
            (false, false) => words("calendar.span.over", &[&first, &from, &to, &end]),
        }
    }

    /// How the event repeats, until when, and in which time zone.
    fn repeats(&self, event: &Entry) -> String {
        let tr = self.ui.translator();
        let repeat = Repeat::of(&event.rule, event.date);
        let mut words = tr.t(Repeat::KEYS[repeat.index()]).into_owned();
        if let Repeat::Weekly { days, .. } = &repeat {
            let on: Vec<String> = ultar_i18n::calendar::WeekStart::Sunday
                .days()
                .iter()
                .zip(days)
                .filter(|(_, on)| **on)
                .map(|(d, _)| ultar_i18n::datefmt::weekday_short_name(*d, tr))
                .collect();
            words = format!("{words} ({})", on.join(", "));
        }
        if let Some(until) = event.until {
            let day = days::near(until, self.now.today, tr);
            words = tr.t_args(
                "calendar.repeats_until",
                &[("how", Arg::Str(&words)), ("day", Arg::Str(&day))],
            );
        }
        words
    }

    /// One event (board *CalendarEvent*): when, how often, reminder, place and note as lines, and
    /// what can be done with it in one row.
    fn event_view(&mut self, one: &Occurrence, event: Option<&Entry>) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let dialog = Dialog::new(Label::data(&one.title)).wide();
        let dialog = self.ui.add(root, dialog)?;
        let span = Label::data(&self.span(one));
        self.fact(dialog, span, true)?;
        if let Some(event) = event {
            self.facts(dialog, one, event)?;
        }
        let button = |key: &str, look| Button::new(Label::key(key)).variant(look);
        let plain = ButtonVariant::Plain;
        self.ends(
            dialog,
            vec![
                (
                    button("calendar.export", ButtonVariant::Quiet),
                    Target::Export,
                ),
                (
                    button("calendar.remove", ButtonVariant::Danger),
                    Target::Remove,
                ),
                (button("calendar.edit", plain), Target::Edit),
                (
                    button("calendar.close", ButtonVariant::Primary),
                    Target::Cancel,
                ),
            ],
        )?;
        for target in [Target::Export, Target::Remove, Target::Edit] {
            if let Some(node) = self.nodes.node(&target) {
                self.ui.set_disabled(node, event.is_none())?;
            }
        }
        Ok(dialog)
    }

    /// The lines below the time, as far as the event has them.
    fn facts(&mut self, dialog: NodeId, one: &Occurrence, event: &Entry) -> Result<(), UiError> {
        let mut lines = Vec::new();
        if one.series {
            lines.push((Label::data(&self.repeats(event)), true));
        }
        let own = own_zone(event, self.here);
        if one.series && own != self.here {
            let zone = Label::key_with("calendar.zone", &[("zone", own.name())]);
            lines.push((zone, true));
        }
        if event.reminder.is_some() {
            let when = reminder(event.reminder, event.all_day, self.ui.translator());
            let words = Label::key_with("calendar.event.reminder", &[("when", &when)]);
            lines.push((words, false));
        }
        for (key, value) in [
            ("calendar.event.place", &event.place),
            ("calendar.event.note", &event.note),
        ] {
            if !value.is_empty() {
                lines.push((Label::key_with(key, &[("text", value)]), false));
            }
        }
        if lines.is_empty() {
            return Ok(());
        }
        let column = Flex::column().gap(Space::S8).cross(CrossAlign::Stretch);
        let column = self.ui.add(dialog, column)?;
        for (words, back) in lines {
            self.fact(column, words, back)?;
        }
        Ok(())
    }

    fn which_view(&mut self, edit: bool, one: &Occurrence) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let title = if edit {
            "calendar.which.edit"
        } else {
            "calendar.which.remove"
        };
        let dialog = self.ui.add(root, Dialog::new(Label::key(title)))?;
        let day = days::near(one.date, self.now.today, self.ui.translator());
        let words = [("name", one.title.as_str()), ("day", day.as_str())];
        self.ui.add(
            dialog,
            small(Label::key_with("calendar.which.text", &words)),
        )?;
        let variant = if edit {
            ButtonVariant::Plain
        } else {
            ButtonVariant::Danger
        };
        let button = |key: &str| Button::new(Label::key(key));
        self.ends(
            dialog,
            vec![
                (button("calendar.cancel"), Target::Cancel),
                (button("calendar.which.all").variant(variant), Target::Whole),
                (button("calendar.which.one").variant(variant), Target::One),
            ],
        )?;
        Ok(dialog)
    }

    /// The window is to close while something in the form is not kept.
    fn leave_view(&mut self, editing: &Editing) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let dialog = self
            .ui
            .add(root, Dialog::new(Label::key("calendar.leave")))?;
        let title = editing.form.title.trim();
        let words = match title {
            "" => Label::key("calendar.leave.text"),
            title => Label::key_with("calendar.leave.named", &[("name", title)]),
        };
        self.ui.add(dialog, small(words))?;
        let button = |key: &str| Button::new(Label::key(key));
        self.ends(
            dialog,
            vec![
                (button("calendar.leave.back"), Target::Back),
                (
                    button("calendar.leave.discard").variant(ButtonVariant::Danger),
                    Target::Discard,
                ),
                (
                    button("calendar.keep").variant(ButtonVariant::Primary),
                    Target::KeepAndClose,
                ),
            ],
        )?;
        Ok(dialog)
    }

    fn file_view(&mut self, file: &File) -> Result<NodeId, UiError> {
        let root = self.ui.root();
        let title = Label::key_with("calendar.file.title", &[("name", &file.name)]);
        let dialog = self.ui.add(root, Dialog::new(title).wide())?;
        let cancel = Button::new(Label::key("calendar.cancel"));
        let found = file.found.as_ref();
        let Some(found) = found.filter(|f| f.events.len() + f.cancelled.len() > 0) else {
            let key = match found {
                None => "calendar.file.unreadable",
                Some(_) => "calendar.file.empty",
            };
            self.ui
                .add(dialog, InfoBar::new(Tone::Warning, Label::key(key)))?;
            let close = Button::new(Label::key("calendar.close"));
            self.ends(dialog, vec![(close, Target::Cancel)])?;
            return Ok(dialog);
        };
        if !found.from.is_empty() {
            let from = Label::key_with("calendar.file.from", &[("name", &found.from)]);
            self.ui.add(dialog, small(from))?;
        }
        self.file_events(dialog, found)?;
        let numbers = [
            ("calendar.file.cancelled", found.cancelled.len(), Tone::Info),
            ("calendar.file.refused", found.refused, Tone::Warning),
        ];
        for (key, count, tone) in numbers {
            if count > 0 {
                let words = Label::key_count(key, "count", count as i64);
                self.ui.add(dialog, InfoBar::new(tone, words))?;
            }
        }
        let count = found.events.len() as i64;
        let take = match count {
            0 => Label::key("calendar.file.apply"),
            n => Label::key_count("calendar.file.take", "count", n),
        };
        let take = Button::new(take).variant(ButtonVariant::Primary);
        self.ends(dialog, vec![(cancel, Target::Cancel), (take, Target::Take)])?;
        Ok(dialog)
    }

    /// The events of a file with their next day (board *CalendarFile*), in a card that scrolls
    /// when it is long. What repeats says so behind its time.
    fn file_events(&mut self, dialog: NodeId, found: &Found) -> Result<(), UiError> {
        let shown = &found.events[..found.events.len().min(FILE_ROWS)];
        if shown.is_empty() {
            return Ok(());
        }
        let card = self.ui.add(dialog, Card::new())?;
        let list = List::new().name(Label::key("calendar.file.events"));
        let list = if shown.len() > 4 {
            let high = FILE_LIST.min(self.ui.size().h / 3.0);
            let sizing = Sizing::AUTO.with_height(high);
            let scroll = self.ui.add_sized(card, Scroll::new(), sizing)?;
            self.ui.add(scroll, list)?
        } else {
            self.ui.add(card, list)?
        };
        for (i, e) in shown.iter().enumerate() {
            let when = ultar_ical::occurrences(e, e.date, 2, self.here);
            let date = when.first().map_or(e.date, |w| w.date);
            let start_minute = when.first().map_or(e.start_minute, |w| w.start_minute);
            let one = occurrence(e, date, start_minute);
            let mut when = self.span(&one);
            if one.series {
                when = format!("{when} · {}", self.repeats(e));
            }
            let item = ListItem::new(Label::data(&e.title)).sublabel(Label::data(&when));
            let mut item = item.whole();
            if i + 1 < shown.len() {
                item = item.separator();
            }
            self.ui.add(list, item)?;
        }
        if found.events.len() > FILE_ROWS {
            let more = (found.events.len() - FILE_ROWS) as i64;
            let words = Label::key_count("calendar.file.more", "count", more);
            self.ui.add(dialog, small(words))?;
        }
        Ok(())
    }
}

fn occurrence(e: &Entry, date: Date, start_minute: u16) -> Occurrence {
    Occurrence {
        id: 0,
        own: e.date,
        date,
        start_minute,
        duration_minutes: e.duration_minutes,
        all_day: e.all_day,
        series: !e.rule.is_empty(),
        title: e.title.clone(),
        place: e.place.clone(),
    }
}
