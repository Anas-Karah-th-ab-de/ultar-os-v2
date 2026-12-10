//! # ultar-terminal – the terminal of Ultar OS
//!
//! A shell with commands in Arabic and English ([`shell`]) and the window around it
//! ([`app`]): tabs, each with its own shell, output and program; the output as a picture
//! drawn by [`ultar_textview::TextView`] (Arabic lines from the right) in the colours and text
//! size of a [`profile`]; search ([`find`]), marking and copying from the output, links that
//! open with Ctrl+click ([`links`]); a command line with history, Ctrl+C to stop a running
//! program with every program it started ([`run`]: each runs in a process group of its own).
//! There is no pseudo-terminal, so full-screen programs are not supported.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod find;
pub mod i18n;
pub mod links;
pub mod profile;
pub mod run;
pub mod shell;
