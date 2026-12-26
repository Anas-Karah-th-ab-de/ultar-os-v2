//! # ultar-camera - the camera: photos and scanned documents
//!
//! * [`source`]: where the pictures come from (the kernel's camera node, one JPEG per read).
//! * [`frame`]: a decoded picture and how it is fitted into the window.
//! * [`scan`]: the document scanner - find the sheet ([`scan::detect`]), straighten it
//!   ([`scan::warp`]), clean it ([`scan::enhance`]).
//! * [`corners`]: the sheet's corners moved by hand.
//! * [`pdf`]: the scanned pages as one PDF file.
//! * [`video`]: recording (the camera's pictures in an AVI file).
//! * [`mic`]: the sound of a video, only after the person's yes in the system dialog.
//! * [`code`], [`web`]: QR codes and bar codes, what they lead to, web addresses.
//! * [`zoom`], [`timer`], [`fingers`]: the middle of the picture, the self-timer, two fingers.
//! * [`store`]: where photos and scans are saved and how they are named.
//! * [`gallery`]: what the camera took, with small pictures (the gallery in the window).
//! * [`app`]: the window.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
mod app_bar;
mod app_code;
mod app_gallery;
mod app_input;
mod app_still;
mod app_text;
mod app_work;
pub mod code;
pub mod corners;
pub mod fingers;
pub mod frame;
pub mod gallery;
pub mod i18n;
pub mod mic;
pub mod pdf;
pub mod scan;
pub mod source;
pub mod store;
pub mod timer;
pub mod video;
pub mod web;
pub mod zoom;
