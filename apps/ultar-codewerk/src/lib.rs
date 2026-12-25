//! Code-Werkstatt (WERKSTATT-PLAN stages W3 and W5): the tools the local helper uses to program
//! an app in Rust and to study a Windows program and rebuild it.
//!
//! * [`project`] lays out a code project from the template; [`files`] reads and writes its
//!   sources, each write judged by [`rules`]; [`bau`] builds and tests it with the toolchain of
//!   the package, offline, and puts the program into the payload the App-Builder packs; a test
//!   program runs in a cell of its own ([`cell`]) that reaches no file of the person.
//! * [`pe`] / [`pe_res`] read a Windows program without running it; [`rebuild`] keeps the
//!   rebuild order (map, description, build plan, comparisons); [`compare`] decides whether an
//!   output of the rebuild equals the original's.
//! * [`analyze`] reports a Windows program for reverse engineering (sections with entropy,
//!   imports and exports, strings, a triage of what its imports allow); [`strings`] finds the
//!   printable text in its bytes. Both only describe; nothing is unpacked, patched or run.
//! * [`agent`] is the door on the bus (`codewerk.act`), served by `ultar-codewerk-agent`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod agent;
pub mod analyze;
pub mod bau;
pub mod cell;
pub mod compare;
pub mod files;
pub mod pe;
pub mod pe_res;
pub mod place;
pub mod project;
pub mod rebuild;
pub mod rules;
pub mod run;
pub mod strings;
