//! `ultar-installer-ui` – the graphical installer of Ultar OS (area 5 "platform", plan §3.0;
//! DESKTOP-SPEC §6, §13; boards `Installer`, `InstallerDisk`, `InstallerDrivers`,
//! `InstallerRepair`, `InstallerSummary`).
//!
//! Layers: [`wizard`] (the 16 steps, pure), [`repair`] (its way for an installed Ultar OS),
//! [`components`] (step 8 rules), [`engine`] (disks: inspect read-only, plan with
//! `ultar_slots::install`, write only with an [`engine::EraseConfirmation`] or an
//! [`engine::repair::RepairConfirmation`]), [`view`] (widget trees from `ultar-ui`), [`app`]
//! (clicks), [`ports`] (device daemon, plan files), [`headless`] (the wizard driven by a spec
//! file, no screen).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod action;
pub mod app;
pub mod assistant;
pub mod components;
pub mod engine;
pub mod firstboot;
pub mod firstboot_settings;
pub mod firstboot_ssh;
pub mod headless;
pub mod headless_repair;
pub mod headless_spec;
pub mod i18n;
pub mod model;
pub mod ports;
pub mod remote_log;
pub mod repair;
pub mod secret;
pub mod ssh_key;
pub mod step;
pub mod strength;
pub mod view;
pub mod wizard;

pub use app::{Exit, InstallerApp};
