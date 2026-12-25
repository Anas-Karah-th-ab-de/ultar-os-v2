//! # ultar-sheet – the spreadsheet of Ultar OS (Excel)
//!
//! Opens and saves `.xlsx` and `.csv` (UTF-8 and Windows-1256), shows the sheets as a grid that
//! only draws what is on screen, edits in the cell and in a formula bar, calculates by
//! dependency ([`ultar_office::calc`]), formats cells, and turns a sheet around for Arabic
//! (column A at the right). The parts:
//!
//! | Module | Job |
//! |---|---|
//! | [`file`] | open / save, atomic, encodings, reasons for failure |
//! | [`saving`] | saving; a file another program wrote meanwhile: overwrite, copy, cancel |
//! | [`recover`] | the copy for crash recovery |
//! | [`book`] | workbook, undo, recalculation |
//! | [`sel`], [`core`], [`ops`] | selection, keys, the commands of the user |
//! | [`frame`], [`draw`] | the visible geometry and the picture of the grid |
//! | [`paper`], [`print`] | a sheet as pages, the print dialog |
//! | [`agent`], [`helper`] | what the assistant may do in the window and with a file (`--helper`) |
//! | [`app`] | the window: tool bar, formula bar, grid, tabs, dialogs |
//! | [`continued`] | what the device mesh is told, for "continue on another device" |
//! | [`place`], [`i18n`] | `files://` URIs and the app's texts |

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod agent;
pub mod app;
pub mod ask;
pub mod book;
mod build;
pub mod cmd;
pub mod continued;
pub mod core;
pub mod draw;
pub mod file;
pub mod frame;
pub mod helper;
pub mod i18n;
pub mod input;
mod losses;
pub mod ops;
pub mod paper;
pub mod pick;
pub mod place;
pub mod print;
pub mod recover;
mod said;
pub mod saving;
pub mod sel;
mod spell;
