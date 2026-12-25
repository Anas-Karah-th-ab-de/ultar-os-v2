//! The form of an event. What is long scrolls between the title and the buttons; a day is
//! chosen in a small month that opens below its button.

use super::dialog::reminder;
use super::{grid, small, Target};
use crate::app::CalendarApp;
use crate::days;
use crate::fields::Field;
use crate::form::{Fault, Form, Repeat, DAY_REMINDERS, REMINDERS};
use crate::sheet::{Editing, Pick};
use ultar_bus::messages::calendar::{MAX_NOTE, MAX_PLACE, MAX_TITLE};
use ultar_i18n::calendar::WeekStart;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Checkbox, Dialog, IconButton, InfoBar, Label, Row, Scroll, Select,
    Switch, TextDirection, TextField, Tone,
};

/// What the title, the buttons and the space around them take of the window's height.
const CHROME: f32 = 56.0 * Space::S4.points();
/// Greatest height of the fields.
const HIGH: f32 = 140.0 * Space::S4.points();
/// Width of the form, and of a field for a time.
const WIDTH: f32 = 110.0 * Space::S4.points();
const TIME: f32 = 22.0 * Space::S4.points();

impl CalendarApp {
    pub(super) fn form_view(&mut self, editing: &Editing) -> Result<NodeId, UiError> {
        let form = &editing.form;
        let root = self.ui.root();
        let title = match (form.id, form.instead_of) {
            (None, None) => "calendar.form.new",
            _ => "calendar.form.edit",
        };
        let width = WIDTH.min(self.ui.size().w - 2.0 * Space::S24.points());
        let dialog = Dialog::new(Label::key(title));
        let dialog = self.ui.add_sized(root, dialog, Sizing::width(width))?;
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
        let name = self.text(
            body,
            "calendar.field.title",
            &form.title,
            MAX_TITLE,
            Field::Title,
        )?;
        if editing.fault == Some(Fault::Title) {
            self.ui
                .set_error(name, Some(Label::key(Fault::Title.key())))?;
        }
        self.when(body, editing)?;
        self.repeats_part(body, editing)?;
        self.remind_part(body, form)?;
        self.text(
            body,
            "calendar.field.place",
            &form.place,
            MAX_PLACE,
            Field::Place,
        )?;
        self.text(
            body,
            "calendar.field.note",
            &form.note,
            MAX_NOTE,
            Field::Note,
        )?;
        if let Some(fault) = editing.fault.filter(|f| *f != Fault::Title) {
            let bar = InfoBar::new(Tone::Danger, Label::key(fault.key()));
            self.ui.add(dialog, bar)?;
        }
        let cancel = Button::new(Label::key("calendar.cancel"));
        let keep = Button::new(Label::key("calendar.keep")).variant(ButtonVariant::Primary);
        let keeps = Target::Form(Field::Keep);
        self.ends(dialog, vec![(cancel, Target::Cancel), (keep, keeps)])?;
        if let Some(node) = self.nodes.node(&keeps) {
            self.ui.set_loading(node, editing.sent)?;
        }
        Ok(dialog)
    }

    fn text(
        &mut self,
        parent: NodeId,
        key: &str,
        text: &str,
        most: usize,
        field: Field,
    ) -> Result<NodeId, UiError> {
        // the service counts bytes, a letter of an Arabic word has two
        let input = TextField::new(Label::key(key))
            .labelled()
            .max_len(most / 2)
            .text(text);
        let node = self.ui.add(parent, input)?;
        Ok(self.nodes.mark(node, Target::Form(field)))
    }

    /// Whole days, start and end.
    fn when(&mut self, body: NodeId, editing: &Editing) -> Result<(), UiError> {
        let form = &editing.form;
        let row = self
            .ui
            .add(body, Row::new(Label::key("calendar.field.all_day")))?;
        let whole = Switch::new(Label::key("calendar.field.all_day"), form.all_day);
        let whole = self.ui.add(row, whole)?;
        self.nodes.mark(whole, Target::Form(Field::AllDay));
        for (key, pick, time, first) in [
            ("calendar.field.from", Pick::From, &form.from.time, true),
            ("calendar.field.to", Pick::To, &form.to.time, false),
        ] {
            self.ui.add(body, small(Label::key(key)))?;
            let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
            let row = self.ui.add(body, row)?;
            self.day_button(row, editing, pick)?;
            if !form.all_day {
                let name = Label::key(format!("{key}_time"));
                let input = TextField::new(name).direction(TextDirection::Ltr);
                let input = input.max_len(8).text(time);
                let input = self.ui.add_sized(row, input, Sizing::width(TIME))?;
                self.nodes.mark(input, Target::Form(Field::Time(first)));
                let wrong = if first { Fault::Start } else { Fault::End };
                if editing.fault == Some(wrong) {
                    self.ui
                        .set_error(input, Some(Label::key("calendar.fault.here")))?;
                }
            }
            self.small_month(body, editing, pick)?;
        }
        if let Some(zone) = form.foreign_zone(self.here) {
            let words = Label::key_with("calendar.zone", &[("zone", zone)]);
            self.ui.add(body, small(words))?;
        }
        Ok(())
    }

    /// The button with the day of `pick`; a press opens its month.
    fn day_button(&mut self, row: NodeId, editing: &Editing, pick: Pick) -> Result<(), UiError> {
        let tr = self.ui.translator();
        let day = days::medium(editing.chosen(pick), tr);
        let name = Label::data(&days::long(editing.chosen(pick), tr));
        let node = self
            .ui
            .add_sized(row, Button::new(Label::data(&day)), Sizing::grow(1))?;
        self.ui.set_accessible_name(node, Some(name))?;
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

    fn choice(
        &mut self,
        body: NodeId,
        key: &str,
        options: Vec<Label>,
        (chosen, field): (usize, Field),
    ) -> Result<(), UiError> {
        let row = self.ui.add(body, Row::new(Label::key(key)))?;
        let select = Select::new(Label::key(key), options).selected(chosen).fit();
        let select = self.ui.add(row, select)?;
        self.nodes.mark(select, Target::Form(field));
        Ok(())
    }

    /// How it repeats, on which days of the week, and until when.
    fn repeats_part(&mut self, body: NodeId, editing: &Editing) -> Result<(), UiError> {
        let form = &editing.form;
        // one occurrence put in the place of another repeats nothing
        if form.instead_of.is_some() {
            return Ok(());
        }
        let known = if form.has_other_rule() { 7 } else { 6 };
        let options = Repeat::KEYS[..known]
            .iter()
            .map(|k| Label::key(*k))
            .collect();
        let chosen = (form.repeat.index(), Field::Repeat);
        self.choice(body, "calendar.field.repeat", options, chosen)?;
        if let Repeat::Weekly { days, .. } = &form.repeat {
            self.weekdays(body, days, form)?;
        }
        if form.repeat == Repeat::Never {
            return Ok(());
        }
        let ends = ["calendar.ends.never", "calendar.ends.day"]
            .map(Label::key)
            .to_vec();
        let chosen = (usize::from(form.until.is_some()), Field::Ends);
        self.choice(body, "calendar.field.ends", ends, chosen)?;
        if form.until.is_some() {
            let row = self.ui.add(body, Flex::row())?;
            self.day_button(row, editing, Pick::Until)?;
            self.small_month(body, editing, Pick::Until)?;
        }
        Ok(())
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

    fn remind_part(&mut self, body: NodeId, form: &Form) -> Result<(), UiError> {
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
        self.choice(
            body,
            "calendar.field.reminder",
            words,
            (chosen, Field::Reminder),
        )
    }
}
