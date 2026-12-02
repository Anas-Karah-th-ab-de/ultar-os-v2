//! # ultar-camera - the camera: photos and scanned documents
//!
//! * [`source`]: where the pictures come from (the kernel's camera node, one JPEG per read).
//! * [`frame`]: a decoded picture and how it is fitted into the window.
//! * [`scan`]: the document scanner - find the sheet ([`scan::detect`]), straighten it
//!   ([`scan::warp`]), clean it ([`scan::enhance`]).
//! * [`pdf`]: the scanned pages as one PDF file.
//! * [`store`]: where photos and scans are saved and how they are named.
//! * [`app`]: the window.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod app;
pub mod frame;
pub mod i18n;
pub mod pdf;
pub mod scan;
pub mod source;
pub mod store;
