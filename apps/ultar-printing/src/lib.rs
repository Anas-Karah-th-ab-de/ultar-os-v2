//! Printing from an app's window (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): one
//! dialog for every app that prints – the printer (added by its address or found in the home
//! network), copies, pages, sides and colour – and the way of the data to the print service.
//!
//! The app names what it prints ([`Paper`]) as a PDF. A printer that takes PDF gets it; any
//! other gets PWG raster, which this library draws page by page ([`raster`]), the backs the
//! way round the printer wants them. The print service never reads a document: the data goes
//! through a pipe, written on a thread of its own while the service sends it on.
//!
//! The system dialog asks the person before a printer is added and before each job; the app
//! only learns the outcome.

#![forbid(unsafe_code)]

pub mod dialog;
pub mod i18n;
pub mod ink;
pub mod pages;
pub mod paper;
pub mod port;
pub mod raster;
mod steps;
pub mod text;
mod view;

pub use dialog::Printing;
pub use paper::Paper;
pub use port::{BusPrinter, Feed, PrintPort};
