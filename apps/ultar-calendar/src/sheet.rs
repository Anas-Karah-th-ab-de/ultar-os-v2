//! What stands above the month: an event, its form, the question whether one or all of a
//! series is meant, the one before the window closes, and what a file holds.

use crate::days::Month;
use crate::form::{Fault, Form};
use ultar_bus::messages::calendar::{Date, Entry, Occurrence};
use ultar_ical::read::Found;

/// A day the form lets the person choose in a small month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The first day.
    From,
    /// The last day.
    To,
    /// The last day of the series.
    Until,
}

/// The form on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing {
    /// What stands in it.
    pub form: Form,
    /// What stood in it at first.
    first: Form,
    /// The day being chosen, and the month shown for it.
    pub pick: Option<(Pick, Month)>,
    /// What was wrong when it was to be kept.
    pub fault: Option<Fault>,
    /// It was sent to the service, the answer is not there yet.
    pub sent: bool,
}

impl Editing {
    /// The form as it opens.
    pub fn new(form: Form) -> Editing {
        Editing {
            first: form.clone(),
            form,
            pick: None,
            fault: None,
            sent: false,
        }
    }

    /// Whether something would be lost.
    pub fn changed(&self) -> bool {
        self.form != self.first
    }

    /// The day chosen so far for `pick`.
    pub fn chosen(&self, pick: Pick) -> Date {
        match pick {
            Pick::From => self.form.from.date,
            Pick::To => self.form.to.date,
            Pick::Until => self.form.until.unwrap_or(self.form.from.date),
        }
    }
}

/// What a file holds, before it is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// The file's name.
    pub name: String,
    /// Its events; `None`: it is no calendar.
    pub found: Option<Found>,
}

/// What stands above the month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sheet {
    /// One occurrence, and its event once the service sent it.
    Event(Occurrence, Option<Box<Entry>>),
    /// The form of an event.
    Form(Box<Editing>),
    /// The window is to close while something in the form is not kept.
    Leave(Box<Editing>),
    /// Only this occurrence, or the whole series? To change (`true`) or to remove it.
    Which(bool, Occurrence, Box<Entry>),
    /// What a file holds.
    File(File),
}
