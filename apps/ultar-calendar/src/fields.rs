//! What the person does in the form of an event.

use crate::app::CalendarApp;
use crate::days::{shift, Month};
use crate::form::{Fault, Repeat, DAY_REMINDERS, REMINDERS};
use crate::sheet::{Editing, Pick, Sheet};
use crate::typed::day_of_text;
use crate::view::Target;
use ultar_ui::event::ActionKind;
use ultar_ui::ui::{NodeId, UiError};

/// A field or button of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Title.
    Title,
    /// Where.
    Place,
    /// Note.
    Note,
    /// Whole days.
    AllDay,
    /// The day of the start, the end or the end of the series: typed, or chosen in the small
    /// month that its sign opens.
    Day(Pick),
    /// The time of the start (`true`) or the end.
    Time(bool),
    /// The small month: its days, and the way to the month before and after.
    Days,
    /// The month before (`false`) or after.
    Month(bool),
    /// How it repeats.
    Repeat,
    /// A day of a weekly event.
    Weekday(usize),
    /// The series ends on a day.
    Ends,
    /// The reminder.
    Reminder,
    /// Keep it.
    Keep,
}

/// The field a fault stands at; `None`: it is none of a single one.
pub(crate) fn field_of(fault: Fault, all_day: bool) -> Option<Field> {
    Some(match fault {
        Fault::Title => Field::Title,
        Fault::Start => Field::Time(true),
        Fault::End if all_day => Field::Day(Pick::To),
        Fault::End => Field::Time(false),
        Fault::Day(pick) => Field::Day(pick),
        Fault::Until => Field::Day(Pick::Until),
        Fault::Other => return None,
    })
}

impl CalendarApp {
    /// What could not be kept is in view, with the keyboard on it.
    pub(crate) fn show_fault(&mut self) -> Result<(), UiError> {
        let Some(Sheet::Form(editing)) = &self.sheet else {
            return Ok(());
        };
        let field = editing
            .fault
            .and_then(|f| field_of(f, editing.form.all_day));
        let node = field.and_then(|f| self.nodes.node(&Target::Form(f)));
        let Some(node) = node else {
            return Ok(());
        };
        self.ui.focus(node)?;
        self.ui.scroll_into_view(node)
    }

    /// Something happened to a field of the form.
    pub(crate) fn field(
        &mut self,
        field: Field,
        node: NodeId,
        kind: &ActionKind,
    ) -> Result<(), UiError> {
        let text = match kind {
            ActionKind::TextChanged => self.ui.text(node)?.to_owned(),
            _ => String::new(),
        };
        let (week, today) = (self.week, self.now.today);
        let order = ultar_i18n::session::reading().date;
        let Some(Sheet::Form(editing)) = &mut self.sheet else {
            return Ok(());
        };
        let anew = match (field, kind) {
            (Field::Keep, ActionKind::Activated) | (_, ActionKind::Submitted) => {
                self.keep();
                self.rebuild()?;
                return self.show_fault();
            }
            (Field::Day(pick), ActionKind::TextChanged) => {
                let settled = editing.typed.settle(Some(pick), order, today);
                let before = editing.form.clone();
                editing.typed.set(pick, &text);
                if let Some(day) = day_of_text(&text, order, today) {
                    choose(editing, pick, day);
                }
                settled || editing.form != before
            }
            (field, ActionKind::TextChanged) => {
                let settled = editing.typed.settle(None, order, today);
                write(editing, field, text) || settled
            }
            (Field::Days, ActionKind::Selected(i)) => {
                let Some((pick, month)) = editing.pick else {
                    return Ok(());
                };
                let first = month.grid(week).first().copied();
                if let Some(day) = first.and_then(|f| shift(f, *i as i64)) {
                    choose(editing, pick, day);
                    editing.typed.clear(pick);
                    editing.pick = None;
                }
                true
            }
            // (a list that opens or closes changes nothing: built anew, it would be gone again)
            (field, kind) => {
                let done = chosen(editing, field, kind);
                if done {
                    editing.typed.settle(None, order, today);
                }
                done
            }
        };
        if anew {
            self.rebuild()?;
        }
        Ok(())
    }
}

/// `text` was typed into `field`. `true`: another field changed with it.
fn write(editing: &mut Editing, field: Field, text: String) -> bool {
    let form = &mut editing.form;
    match field {
        Field::Title => form.title = text,
        Field::Place => form.place = text,
        Field::Note => form.note = text,
        Field::Time(false) => form.to.time = text,
        Field::Time(true) => {
            let before = form.to.clone();
            form.starts_at(&text);
            return form.to != before;
        }
        _ => {}
    }
    false
}

/// `day` was chosen or typed for `pick`; a small month that is open for it shows it.
fn choose(editing: &mut Editing, pick: Pick, day: ultar_bus::messages::calendar::Date) {
    match pick {
        Pick::From => editing.form.starts_on(day),
        Pick::To => editing.form.to.date = day,
        Pick::Until => editing.form.until = Some(day),
    }
    if let Some((_, month)) = editing.pick.as_mut().filter(|(open, _)| *open == pick) {
        *month = Month::of(day);
    }
}

/// The choices of the form. `false`: nothing was chosen.
fn chosen(editing: &mut Editing, field: Field, kind: &ActionKind) -> bool {
    match (field, kind) {
        (Field::AllDay, ActionKind::Toggled(on)) => {
            editing.form.whole(*on);
            editing.pick = None;
        }
        (Field::Day(pick), ActionKind::Activated) => {
            let open = editing.pick.is_some_and(|(p, _)| p == pick);
            let month = Month::of(editing.chosen(pick));
            editing.pick = (!open).then_some((pick, month));
        }
        (Field::Month(later), ActionKind::Activated) => {
            if let Some((_, month)) = &mut editing.pick {
                *month = month.step(if later { 1 } else { -1 }).unwrap_or(*month);
            }
        }
        (Field::Repeat, ActionKind::Selected(i)) => {
            let form = &mut editing.form;
            form.repeat = Repeat::at(*i, form.from.date, form.first_rule());
            if form.repeat == Repeat::Never {
                form.until = None;
                editing.typed.clear(Pick::Until);
            }
        }
        (Field::Weekday(i), ActionKind::Toggled(on)) => {
            if let Repeat::Weekly { days, .. } = &mut editing.form.repeat {
                days[i] = *on;
            }
        }
        (Field::Ends, ActionKind::Selected(i)) => {
            let from = editing.form.from.date;
            // three months, until the person chooses another day
            editing.form.until = (*i == 1).then(|| shift(from, 91).unwrap_or(from));
            editing.typed.clear(Pick::Until);
            editing.pick = None;
        }
        (Field::Reminder, ActionKind::Selected(i)) => {
            let offered: &[Option<u32>] = if editing.form.all_day {
                &DAY_REMINDERS
            } else {
                &REMINDERS
            };
            if let Some(reminder) = offered.get(*i) {
                editing.form.reminder = *reminder;
            }
        }
        _ => return false,
    }
    true
}
