//! The Ultar media player: plays the sound or video file Files hands over, steps through the
//! music and videos of its folder, pauses and moves in the file.
//!
//! The player itself is `ultar-playback` (shared with the browser): this crate is its window.
//! [`files`] knows which files the app takes and opens them below the granted areas without
//! following a link; [`frame`] fits a video picture into the window, [`overlay`] a subtitle that
//! is a picture over it; [`app`] is the window;
//! [`continued`] tells the device mesh what plays, for "continue on another device".

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
mod app_bar;
mod app_list;
mod app_more;
mod app_open;
mod app_pane;
mod app_pictures;
mod app_state;
mod app_subs;
mod app_tools;
pub mod continued;
pub mod files;
pub mod frame;
pub mod i18n;
pub mod languages;
pub mod overlay;
pub mod playlist;
pub mod subtitles;
