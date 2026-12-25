//! The Ultar drives app: the storage of the device and its drives – how full they are,
//! ejecting a drive, erasing and formatting a removable one – and the disks as a whole: their
//! partitions, their health, erasing one for good (OFFEN-PLAN 9.9a, 9.9c, 9.13).
//!
//! Everything it shows and does is the drive service's (`volumes.*`); the app is its window.
//! The service decides what may be formatted (never a disk built into the computer) and changes a
//! disk as a whole only after an administrator confirmed exactly that in the system dialog, never
//! the one the system lies on: a mistake here cannot reach further.

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod change;
pub mod i18n;
pub mod port;
