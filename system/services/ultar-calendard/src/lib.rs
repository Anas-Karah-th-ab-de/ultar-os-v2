//! `ultar-calendard` – the calendar service of Ultar OS (area 4, system services).
//!
//! Keeps the events of each person in a checked state file (`<dir>/<name>.events`, atomic,
//! CRC-32, at most 4096 events) and answers for the person in front (`session.state`), in that
//! person's time zone: `calendar.day` for the shell's calendar sheet; `calendar.range`, `get`,
//! `put`, `skip`, `import` and `all` for the calendar app – with series, whole days, time zones
//! and what an `.ics` file brings (the app reads the file, this service never sees it). It says
//! when an event is about to begin ([`remind`]). `calendar.changed` tells followers to ask again.
//! A damaged file is never overwritten: that person's calendar answers `Unavailable` until it is
//! repaired. The file of the version before (`<name>.cal`) is read once and stays as it is.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod book;
pub mod old;
pub mod remind;
pub mod service;

pub use book::Book;
pub use service::CalendarService;
