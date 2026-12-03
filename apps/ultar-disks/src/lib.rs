//! The Ultar drives app: the storage of the device and its drives – how full they are,
//! ejecting a drive, erasing and formatting a removable one.
//!
//! Everything it shows and does is the drive service's (`volumes.*`); the app is its window.
//! The service decides what may be formatted (never a disk built into the computer), so a
//! mistake here cannot reach further than a removable drive of the person in front.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod i18n;
pub mod port;
