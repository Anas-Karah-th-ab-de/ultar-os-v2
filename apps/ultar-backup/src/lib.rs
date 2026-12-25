//! `ultar-backup` – the person's files on a drive, encrypted, with their earlier versions
//! (OFFEN-PLAN 11.23 b, `docs/technik/apps.md`).
//!
//! | Module | |
//! |---|---|
//! | [`vault`] | the backup itself: made, filled, brought back, checked (`rustic_core`, restic's format) |
//! | [`others`] | what other devices have in it |
//! | [`back`] | the files of a version, written into a new folder |
//! | [`drive`] | the folder on the drive it lies in, and how far a run is |
//! | [`fault`] | why something did not work |
//! | [`places`] | the person's areas and the drives as the app's cell shows them |
//! | [`offer`] | which drives are offered for a new backup, and how much it needs |
//! | [`store`], [`secret`] | what the device keeps: the backup's name and key, how the last run went |
//! | [`plan`] | the settings `backup.*`, the device's name, and when the next version is due |
//! | [`job`] | what takes a while, on a thread of its own |
//! | [`outside`] | the bus: the settings, what the drives are |
//! | [`service`] | the background program (`--service`): a version when one is due |
//! | [`app`] | the window |

#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod app;
pub mod back;
pub mod drive;
pub mod fault;
pub mod i18n;
pub mod job;
pub mod offer;
pub mod others;
pub mod outside;
pub mod places;
pub mod plan;
pub mod secret;
pub mod service;
pub mod store;
pub mod vault;
