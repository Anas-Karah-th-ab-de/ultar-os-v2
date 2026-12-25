//! What the person does in the form of an event.

use crate::app::CalendarApp;
use crate::days::{shift, Month};
use crate::form::{Repeat, DAY_REMINDERS, REMINDERS};
use crate::sheet::{Editing, Pick, Sheet};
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
    /// The day of the start, the end or the end of the series.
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

impl CalendarApp {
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
        let week = self.week;
        let Some(Sheet::Form(editing)) = &mut self.sheet else {
            return Ok(());
        };
        match (field, kind) {
            (Field::Keep, ActionKind::Activated) | (_, ActionKind::Submitted) => self.keep(),
            (Field::Title, ActionKind::TextChanged) => {
                editing.form.title = text;
                return Ok(());
            }
            (Field::Place, ActionKind::TextChanged) => {
                editing.form.place = text;
                return Ok(());
            }
            (Field::Note, ActionKind::TextChanged) => {
                editing.form.note = text;
                return Ok(());
            }
            (Field::Time(false), ActionKind::TextChanged) => {
                editing.form.to.time = text;
                return Ok(());
            }
            (Field::Time(true), ActionKind::TextChanged) => {
                let before = editing.form.to.clone();
                editing.form.starts_at(&text);
                if editing.form.to == before {
                    return Ok(());
                }
            }
            (Field::Days, ActionKind::Selected(i)) => {
                let Some((pick, month)) = editing.pick else {
                    return Ok(());
                };
                let first = month.grid(week).first().copied();
                if let Some(day) = first.and_then(|f| shift(f, *i as i64)) {
                    choose(editing, pick, day);
                }
            }
            // (a list that opens or closes changes nothing: built anew, it would be gone again)
            (field, kind) => {
                if !chosen(editing, field, kind) {
                    return Ok(());
                }
            }
        }
        self.rebuild()
    }
}

/// A day was chosen for `pick`; the small month closes.
fn choose(editing: &mut Editing, pick: Pick, day: ultar_bus::messages::calendar::Date) {
    match pick {
        Pick::From => editing.form.starts_on(day),
        Pick::To => editing.form.to.date = day,
        Pick::Until => editing.form.until = Some(day),
    }
    editing.pick = None;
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
