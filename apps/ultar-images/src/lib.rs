//! # ultar-images – the picture viewer of Ultar OS
//!
//! Opens the picture Files hands over (`files://<area>/<path>`), steps through the other
//! pictures of its folder, zooms, moves and turns it. It only looks: nothing is written.
//!
//! * [`place`]: the picture and its folder below the granted areas (never through a link).
//! * [`decode`]: the file as pixels – the `image` crate's decoders with explicit limits.
//! * [`view`]: how the picture sits in the window (fit, zoom, move, turn) and its pixels.
//! * [`text`]: the text in the picture, read by the device's text recognition service.
//! * [`change`], [`paper`]: the picture turned, and as a page for the printer.
//! * [`app`]: the window.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
mod app_bar;
mod app_input;
mod app_more;
mod app_print;
pub mod app_text;
pub mod change;
pub mod decode;
pub mod i18n;
pub mod paper;
pub mod place;
pub mod svg;
pub mod text;
pub mod view;
