//! The Ultar handbook app (boards ManualReader, CompactManual; OFFEN-PLAN 5.13): the system's
//! handbook (`rootfs/usr/share/ultar/handbuch/{de,en,ar}.md`, the same the helper answers
//! from) to read – the sections in groups, a search over titles, search words and text, the
//! language of the handbook, and "Ask the helper about this". What is planned and not built
//! yet stands in a box of its own ("Planned, not built yet"), never as something the system
//! does.
//!
//! The texts are the system's own (built into the app, signed with it); asking the helper only
//! names the section to the shell, which puts the question into the helper's field – the person
//! sends it.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod book;
pub mod i18n;
pub mod port;
pub mod view;
