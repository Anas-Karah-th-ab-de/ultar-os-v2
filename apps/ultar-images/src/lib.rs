//! # ultar-images – the picture viewer of Ultar OS
//!
//! Opens the picture Files hands over (`files://<area>/<path>`) or the person chooses, steps
//! through the other pictures of its folder, zooms, moves and turns it, shows them one after
//! the other, and cuts a part out. The person's pictures stay as they are: what was changed
//! goes into a new file the person names.
//!
//! * [`place`]: the picture and its folder below the granted areas (never through a link).
//! * [`load`]: reading on a thread of its own, given up when nobody waits for it any more.
//! * [`reader`]: every file is read in a process apart without rights, which can be stopped.
//! * [`decode`], [`svg`]: the file as pixels there – the `image` crate's decoders and `resvg`,
//!   with explicit limits.
//! * [`view`]: how the picture sits in the window (fit, zoom, move, turn) and its pixels.
//! * `ultar_textscan` (a library of its own): the text in the picture, read by the device's text
//!   recognition service.
//! * [`crop`], [`change`], [`save`], [`paper`]: a part of the picture, the picture turned or made
//!   smaller, as the bytes of a new file, and as a page for the printer.
//! * [`app`]: the window; its parts are the cut ([`app_cut`]), the slide show ([`app_show`]), the
//!   text ([`app_text`]) and what is blacked out of it ([`app_black`]), the desktop's background
//!   ([`app_wall`]) and the question about a changed picture that is not saved ([`app_leave`]).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
mod app_bar;
pub mod app_black;
pub mod app_cut;
mod app_files;
mod app_focus;
mod app_input;
pub mod app_leave;
mod app_more;
mod app_play;
mod app_print;
pub mod app_show;
pub mod app_text;
pub mod app_wall;
pub mod change;
pub mod command;
pub mod crop;
pub mod decode;
pub mod i18n;
pub mod load;
pub mod paper;
pub mod place;
pub mod reader;
pub mod save;
pub mod svg;
pub mod view;
