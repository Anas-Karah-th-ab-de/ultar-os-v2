//! `ultar-reader` – the screen reader of Ultar OS (OFFEN-PLAN 1.5, 1.9;
//! `docs/archiv/integration/ultar-reader.md`).
//!
//! The compositor tells it the operating tree of the surface that has the keys – a window, a
//! system dialog, a sheet of the shell, the lock screen – and again after every change (right
//! `ui.screen-reader`, `ultar_surface::proto::tree`). What of it is spoken decides [`Reader`],
//! without a clock, a bus or sound; [`words`] says how a node reads, [`echo`] what of a changed
//! text; [`Mouth`] speaks one line after the other and stops at once; [`voice`] is the speech
//! output of the package `espeak-ng`, each piece of a line in the voice of its script.
//! [`ReaderService`] ties it to the settings `accessibility.screen_reader` and
//! `accessibility.reader_rate` and to the key Super+Alt+S, which always works.
//!
//! Nothing is written down: no text it reads reaches the log or a file. A password field has no
//! value in the tree; the reader says only that it is one.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod echo;
pub mod keys;
pub mod mouth;
pub mod reader;
pub mod script;
pub mod service;
pub mod voice;
pub mod words;

pub use mouth::Mouth;
pub use reader::{Out, Reader};
pub use service::ReaderService;
