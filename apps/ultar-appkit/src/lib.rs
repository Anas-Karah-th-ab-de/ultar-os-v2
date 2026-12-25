//! `ultar-appkit` – apps from finished parts (area 6, apps).
//!
//! The helper does not write an app from nothing. It writes a **plan** ([`plan`]): which
//! tables the app keeps, which screens it shows and which finished parts ([`parts`]) stand on
//! them – a list, a form, a search, a sum, a stock warning, a standard document. The parts
//! are code of this library, tested once; the plan only names them and says which table and
//! fields they work on. A plan that names a part that does not exist, or uses one on fields it
//! cannot work with, is refused with the reason in words ([`plan::fault`]).
//!
//! What is here: the catalogue of parts, the plan and its check, the rows of a table with
//! the small functions ([`data`]), starting an app from a sheet such as an Excel stock list
//! ([`import`]) or adding a sheet's rows to it ([`incoming`]), the standard documents as PDF
//! ([`report`]), the templates an app starts from
//! ([`templates`]), the checked steps that extend a plan ([`change`]), and the running app
//! ([`run`]) with its window ([`window`], [`program`], feature `gui`; program `ultar-appkit-run`),
//! its ways to a file of the person and to the camera ([`outside`]) and the reading of codes
//! ([`scan`]).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod change;
pub mod data;
pub mod i18n;
pub mod import;
pub mod incoming;
#[cfg(feature = "gui")]
pub mod outside;
pub mod parts;
pub mod plan;
#[cfg(feature = "gui")]
pub mod program;
pub mod report;
pub mod run;
pub mod templates;
#[cfg(feature = "gui")]
pub mod scan;
#[cfg(feature = "gui")]
pub mod window;
