//! Text from pictures for the apps (OFFEN-PLAN 5.2b and 5.7, `docs/technik/helfer.md`):
//! what an app needs around the text recognition service.
//!
//! | Module | |
//! |---|---|
//! | [`port`] | the way to the service (`ocr.read` on the bus) and why it may fail |
//! | [`shot`] | a picture's pixels, made small enough for the service |
//! | [`scan`] | reading beside the window: asked, reading, the lines, or why not |
//! | [`words`] | the words of a line with their places; hidden text for a page (PDF) |
//! | [`card`] | what was read as a list, to be copied line by line, whole or as a table |
//! | [`pick`] | the same on the picture itself: frames, words marked by dragging, the keyboard |
//! | [`mark`] | drawing frames and marks into a picture's pixels |
//!
//! The picture is handed to the service on this device and nowhere else; nothing is kept.

#![forbid(unsafe_code)]

pub mod card;
pub mod i18n;
pub mod mark;
pub mod pick;
pub mod port;
pub mod scan;
pub mod shot;
pub mod words;

pub use card::{Asked, Card};
pub use pick::{Pick, Picked};
pub use port::{bus_reader, Reader, TextError};
pub use scan::{Scan, State};
pub use shot::Shot;
pub use ultar_bus::messages::ocr::TextLine;
