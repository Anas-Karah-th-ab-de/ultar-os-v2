//! Text from pictures for the apps (OFFEN-PLAN 5.2b and 5.7,
//! `docs/archiv/integration/texterkennung.md`): what an app needs around the text recognition service.
//!
//! | Module | |
//! |---|---|
//! | [`port`] | the way to the service (`ocr.read` on the bus) and why it may fail |
//! | [`shot`] | a picture's pixels, made small enough for the service |
//! | [`scan`] | reading beside the window: asked, reading, the lines, or why not |
//! | [`words`] | the words of a line with their places; hidden text for a page (PDF) |
//! | [`card`] | what was read, to be copied line by line, whole or as a table |
//!
//! The picture is handed to the service on this device and nowhere else; nothing is kept.

#![forbid(unsafe_code)]

pub mod card;
pub mod i18n;
pub mod port;
pub mod scan;
pub mod shot;
pub mod words;

pub use card::{Asked, Card};
pub use port::{bus_reader, Reader, TextError};
pub use scan::{Scan, State};
pub use shot::Shot;
pub use ultar_bus::messages::ocr::TextLine;
