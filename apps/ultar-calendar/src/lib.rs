//! The Ultar calendar (OFFEN-PLAN 11.14, 11.23a): the month, what comes next, new events, whole
//! days, series and reminders; an invitation or another calendar (`.ics`) is read and written.
//!
//! The events belong to the calendar service (`calendar.*`, `ultar-calendard`); this window asks
//! it and never waits for it ([`port`]). A file from outside is read here, in the app's cell
//! (`ultar-ical`, library `icalendar`); the service only gets checked events. Drafts of the boards:
//! *Calendar*, *CalendarEvent*, *CalendarForm*, *CalendarSeries*, *CalendarFile*
//! (`docs/technik/apps.md`).

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod days;
pub mod fields;
pub mod files;
pub mod form;
pub mod i18n;
pub mod now;
pub mod port;
pub mod sheet;
pub mod typed;
pub mod view;

pub use app::{CalendarApp, Effect};
pub use form::Form;
pub use now::Now;
pub use sheet::Sheet;
