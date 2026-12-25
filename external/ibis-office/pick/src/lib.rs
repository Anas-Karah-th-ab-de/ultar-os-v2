//! `ultar-office-pick` – the file dialog of Ultar Office ("Open", "Save as").
//!
//! ibisOffice has no system dialog on Ultar: its platform layer starts this program as a
//! child process in the same app cell and reads the answer from its standard output
//! (`external/ibis-office/README.md`). The command line and the answer are a contract, see
//! [`args`] and [`output`].
//!
//! One file to open or to save is asked for through the system's own choice, the Files window
//! in the security frame ([`bridge`]); the window here is for several files, for folders and for
//! a system without that choice. The document that was chosen is what the office shows next, which
//! is said to the device mesh ([`shown`]).
//!
//! What it may show and hand out is fixed here, not by the caller: only real folders and
//! files below the sub-folders of the granted areas ([`place`], [`name`]), never through a symbolic
//! link, never a hidden entry.
//!
//! Layout as docs/referenz/APP-REGELN.md §2: [`state`], [`action`], [`update`] (pure logic),
//! [`view`] (widget trees from `ultar-ui` only), [`app`] (the glue the binary and the tests
//! drive), `main.rs` (start and loop).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]

pub mod action;
pub mod app;
pub mod args;
pub mod bridge;
pub mod i18n;
pub mod kind;
pub mod name;
pub mod output;
pub mod place;
pub mod shown;
pub mod state;
pub mod update;
pub mod view;

pub use app::App;
