//! The form of an event (board *CalendarForm*). What is long scrolls between the title and the
//! buttons; a day is typed, or chosen in a small month that the sign in its field opens.

use super::dialog::reminder;
use super::{grid, small, Target};
use crate::app::CalendarApp;
use crate::fields::{field_of, Field};
use crate::form::{Fault, Form, Repeat, DAY_REMINDERS, REMINDERS};
use crate::sheet::{Editing, Pick};
use crate::typed::day_text;
use ultar_bus::messages::calendar::{MAX_NOTE, MAX_PLACE, MAX_TITLE};
use ultar_i18n::calendar::WeekStart;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, IconButton, InfoBar, Label, Scroll, Select, Text,
    TextDirection, TextField, Tone,
};

/// What the title, the buttons and the space around them take of the window's height.
const CHROME: f32 = 56.0 * Space::S4.points();
/// Greatest height of the fields.
const HIGH: f32 = 140.0 * Space::S4.points();
/// From this width of the window on, two fields stand side by side.
const PAIRS: f32 = 140.0 * Space::S4.points();

/// A line of fields: the node they stand in, and the room each of them takes.
type Line = (NodeId, Sizing);

impl CalendarApp {
    pub(super) fn form_view(&mut self, editing: &Editing) -> Result<NodeId, UiError> {
        let form = &editing.form;
        let title = match (form.id, form.instead_of) {
            (None, None) => "calendar.form.new",
            _ => "calendar.form.edit",
        };
        let root = self.ui.root();
        let dialog = self.ui.add(root, Dialog::new(Label::key(title)).wide())?;
        let high = (self.ui.size().h - CHROME).clamp(CHROME, HIGH);
        // (the bar of the scrolling part stands beside the fields, not on them)
        let beside = Padding {
            end: Some(Space::S12),
            ..Padding::NONE
        };
        let body = Flex::column().gap(Space::S12).cross(CrossAlign::Stretch);
        let body = Scroll::new().flex(body.padding(beside));
        let body = self
            .ui
            .add_sized(dialog, body, Sizing::AUTO.with_height(high))?;
        self.fields = Some(body);
        let title = (form.title.as_str(), MAX_TITLE, Field::Title);
        self.text(body, "calendar.field.title", title)?;
        self.when(body, editing)?;
        self.repeats_part(body, editing)?;
        for (key, value, most, field) in [
            ("calendar.field.place", &form.place, MAX_PLACE, Field::Place),
            ("calendar.field.note", &form.note, MAX_NOTE, Field::Note),
        ] {
            self.text(body, key, (value, most, field))?;
        }
        self.fault(dialog, editing)?;
        let cancel = Button::new(Label::key("calendar.cancel"));
        let keep = Button::new(Label::key("calendar.keep")).variant(ButtonVariant::Primary);
        let keeps = Target::Form(Field::Keep);
        self.ends(dialog, vec![(cancel, Target::Cancel), (keep, keeps)])?;
        if let Some(node) = self.nodes.node(&keeps) {
            self.ui.set_loading(node, editing.sent)?;
        }
        Ok(dialog)
    }

    /// What was wrong when it was to be kept stands below its field; above the buttons, where it
    /// is none of a single one.
    fn fault(&mut self, dialog: NodeId, editing: &Editing) -> Result<(), UiError> {
        let Some(fault) = editing.fault else {
            return Ok(());
        };
        let all_day = editing.form.all_day;
        let words = match fault {
            Fault::End if all_day => Label::key("calendar.fault.end_day"),
            Fault::Day(_) => {
                let order = ultar_i18n::session::reading().date;
                let like = day_text(self.now.today, order, self.ui.translator());
                Label::key_with(fault.key(), &[("day", &like)])
            }
            fault => Label::key(fault.key()),
        };
        let field = field_of(fault, all_day).map(Target::Form);
        match field.and_then(|f| self.nodes.node(&f)) {
            Some(node) => self.ui.set_error(node, Some(words)),
            None => {
                let bar = InfoBar::new(Tone::Danger, words);
                self.ui.add(dialog, bar).map(|_| ())
            }
        }
    }

    /// A line for fields side by side; on a phone one below the other.
    fn line(&mut self, body: NodeId) -> Result<Line, UiError> {
        let (line, each) = if self.ui.size().w >= PAIRS {
            (Flex::row().cross(CrossAlign::Start), Sizing::grow(1))
        } else {
            (Flex::column().cross(CrossAlign::Stretch), Sizing::AUTO)
        };
        Ok((self.ui.add(body, line.gap(Space::S12))?, each))
    }

    fn text(
        &mut self,
        parent: NodeId,
        key: &str,
        (text, most, field): (&str, usize, Field),
    ) -> Result<(), UiError> {
        // the service counts bytes, a letter of an Arabic word has two
        let input = TextField::new(Label::key(key))
            .labelled()
            .max_len(most / 2)
            .text(text);
        let node = self.ui.add(parent, input)?;
        self.nodes.mark(node, Target::Form(field));
        Ok(())
    }

    /// Whole days, start and end.
    fn when(&mut self, body: NodeId, editing: &Editing) -> Result<(), UiError> {
        let form = &editing.form;
        let whole = Checkbox::new(Label::key("calendar.field.all_day"), form.all_day);
        let whole = self.ui.add(body, whole.wide())?;
        self.nodes.mark(whole, Target::Form(Field::AllDay));
        let start = ("calendar.field.from", Pick::From, &form.from.time);
        let end = ("calendar.field.to", Pick::To, &form.to.time);
        if form.all_day {
            let line = self.line(body)?;
            self.day_field(line, start.0, editing, Pick::From)?;
            self.day_field(line, end.0, editing, Pick::To)?;
            self.small_month(body, editing, Pick::From)?;
            return self.small_month(body, editing, Pick::To);
        }
        for (key, pick, time) in [start, end] {
            let line = self.line(body)?;
            self.day_field(line, key, editing, pick)?;
            let input = TextField::new(Label::key(format!("{key}_time"))).labelled();
            let input = input.direction(TextDirection::Ltr).max_len(8).text(time);
            let input = self.ui.add_sized(line.0, input, line.1)?;
            let first = pick == Pick::From;
            self.nodes.mark(input, Target::Form(Field::Time(first)));
            self.small_month(body, editing, pick)?;
        }
        if let Some(zone) = form.foreign_zone(self.here) {
            let words = Label::key_with("calendar.zone", &[("zone", zone)]);
            self.ui.add(body, small(words))?;
        }
        Ok(())
    }

    /// The field with the day of `pick`: typed as `26.11.2026`; the sign at its end opens the
    /// month to choose it in (the board has only the field: which day of the week it is, only a
    /// month shows).
    fn day_field(
        &mut self,
        (line, each): Line,
        key: &str,
        editing: &Editing,
        pick: Pick,
    ) -> Result<(), UiError> {
        let order = ultar_i18n::session::reading().date;
        let day = day_text(editing.chosen(pick), order, self.ui.translator());
        let text = editing.typed.get(pick).unwrap_or(&day);
        let input = TextField::new(Label::key(key))
            .labelled()
            .direction(TextDirection::Ltr)
            .max_len(10)
            .text(text)
            .end_action(IconId::Calendar, Label::key("calendar.field.month"));
        let node = self.ui.add_sized(line, input, each)?;
        self.nodes.mark(node, Target::Form(Field::Day(pick)));
        Ok(())
    }

    fn small_month(&mut self, body: NodeId, editing: &Editing, pick: Pick) -> Result<(), UiError> {
        let Some((_, month)) = editing.pick.filter(|(p, _)| *p == pick) else {
            return Ok(());
        };
        let row = Flex::row().gap(Space::S4).cross(CrossAlign::Center);
        let row = self.ui.add(body, row)?;
        let title = Label::data(&month.title(self.ui.translator()));
        self.ui
            .add_sized(row, super::heading(title, TypeSize::S15), Sizing::grow(1))?;
        for (icon, key, later) in [
            (IconId::Back, "calendar.prev", false),
            (IconId::Forward, "calendar.next", true),
        ] {
            let node = self.ui.add(row, IconButton::new(icon, Label::key(key)))?;
            self.nodes.mark(node, Target::Form(Field::Month(later)));
        }
        let days = (editing.chosen(pick), self.now.today);
        let days = grid(month, days, self.week, self.ui.translator(), |_| 0);
        let days = self.ui.add(body, days)?;
        self.nodes.mark(days, Target::Form(Field::Days));
        Ok(())
    }

    /// A choice with its name above it, as the fields have theirs.
    fn choice(
        &mut self,
        (line, each): Line,
        key: &str,
        options: Vec<Label>,
        (chosen, field): (usize, Field),
    ) -> Result<(), UiError> {
        let column = Flex::column().gap(Space::S4).cross(CrossAlign::Stretch);
        let column = self.ui.add_sized(line, column, each)?;
        let name = TextSpec::new(TypeSize::S13).weight(Weight::Medium);
        self.ui.add(column, Text::new(Label::key(key)).spec(name))?;
        let select = Select::new(Label::key(key), options).selected(chosen);
        let select = self.ui.add(column, select)?;
        self.nodes.mark(select, Target::Form(field));
        Ok(())
    }

    /// How it repeats, the reminder, and below them on which days of the week and until when.
    fn repeats_part(&mut self, body: NodeId, editing: &Editing) -> Result<(), UiError> {
        let form = &editing.form;
        let line = self.line(body)?;
        // one occurrence put in the place of another repeats nothing
        if form.instead_of.is_some() {
            return self.remind_part(line, form);
        }
        let known = if form.has_other_rule() { 7 } else { 6 };
        let options = Repeat::KEYS[..known]
            .iter()
            .map(|k| Label::key(*k))
            .collect();
        let chosen = (form.repeat.index(), Field::Repeat);
        self.choice(line, "calendar.field.repeat", options, chosen)?;
        self.remind_part(line, form)?;
        if let Repeat::Weekly { days, .. } = &form.repeat {
            self.weekdays(body, days, form)?;
        }
        if form.repeat == Repeat::Never {
            return Ok(());
        }
        let line = self.line(body)?;
        let ends = ["calendar.ends.never", "calendar.ends.day"]
            .map(Label::key)
            .to_vec();
        let chosen = (usize::from(form.until.is_some()), Field::Ends);
        self.choice(line, "calendar.field.ends", ends, chosen)?;
        if form.until.is_some() {
            self.day_field(line, "calendar.field.until", editing, Pick::Until)?;
        }
        self.small_month(body, editing, Pick::Until)
    }

    /// The days of a weekly event, in the order of the person's week; its first day stays.
    fn weekdays(&mut self, body: NodeId, on: &[bool; 7], form: &Form) -> Result<(), UiError> {
        let row = self.ui.add(body, Flex::row().gap(Space::S12).wrap())?;
        for day in self.week.days() {
            let sunday = WeekStart::Sunday.days();
            let i = sunday.iter().position(|d| *d == day).unwrap_or(0);
            let name = ultar_i18n::datefmt::weekday_short_name(day, self.ui.translator());
            let first = crate::form::weekday(form.from.date) == i;
            let check = Checkbox::new(Label::data(&name), on[i] || first);
            let check = self.ui.add(row, check)?;
            self.nodes.mark(check, Target::Form(Field::Weekday(i)));
            self.ui.set_disabled(check, first)?;
        }
        Ok(())
    }

    fn remind_part(&mut self, line: Line, form: &Form) -> Result<(), UiError> {
        let offered: &[Option<u32>] = if form.all_day {
            &DAY_REMINDERS
        } else {
            &REMINDERS
        };
        let tr = self.ui.translator();
        let mut words: Vec<Label> = offered
            .iter()
            .map(|r| Label::data(&reminder(*r, form.all_day, tr)))
            .collect();
        let chosen = offered.iter().position(|r| *r == form.reminder);
        // another program's reminder stands at the end, until the person chooses one
        let chosen = chosen.unwrap_or_else(|| {
            words.push(Label::data(&reminder(form.reminder, form.all_day, tr)));
            words.len() - 1
        });
        let chosen = (chosen, Field::Reminder);
        self.choice(line, "calendar.field.reminder", words, chosen)
    }
}
