//! # ultar-launcher – every app in its own cell
//!
//! **Area:** system core (area 3, PLAN.md §3.0); the step "apps as own
//! processes in a cell with rights from the manifest" of phase P5 (§8),
//! built on the kernel's isolation (§3.7: namespaces, groups, rights).
//!
//! What every app gets:
//!
//! * its **own user id**, from a reserved range, kept for ever (also after
//!   uninstalling; never given to another app) – [`store`];
//! * its **own data directory** (`0700`, owned by its user) – [`datadir`];
//! * its **own memory group** `apps/<app>` with the limits of its manifest,
//!   capped by its profile – [`profile`], [`plan`];
//! * a **cell**: mount + pid namespaces, a read-only view of the system,
//!   a private `/tmp`, its data directory as the only writable place,
//!   no network unless granted – [`cell`];
//! * **no kernel rights** and exactly the permissions its signed manifest
//!   declares and the user granted – [`manifest`], [`perm`]; its `ui.*`
//!   permissions reach the compositor through [`rightsfile`].
//!
//! Requests come over the bus (`ultar_bus::messages::launcher`, served by
//! [`service`]); the shell is the caller, `ulaunch` the administrator's tool.
//! Starts are single-instance per app and role, activation tokens of the
//! compositor are handed to the app, background services are restarted
//! after their policy ([`policy`]), output goes to the log service under
//! the app's name ([`appid::AppId::log_name`]). The window of an app from another system
//! that is not looked at can be held and woken by its data ([`sleep`]; off as shipped).
//!
//! Works on Linux (development) and on the Ultar kernel: what the kernel
//! lacks is detected ([`platform`]) and stops a start unless the operator
//! accepted it (fail closed).

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

pub mod about;
pub mod appid;
pub mod areas;
mod askright;
pub mod atomic;
pub mod autoclean;
pub mod busnames;
pub mod caches;
mod callerpath;
mod cancel;
pub mod cell;
pub mod cellfiles;
pub mod clean;
pub mod cleanup;
pub mod config;
pub mod confirm;
pub mod datadir;
pub mod defaults;
pub mod error;
pub mod follow;
pub mod foreign;
pub mod free;
pub mod handover;
pub mod ident;
pub mod image_keys;
pub mod install;
mod instances;
pub mod jobs;
pub mod launcher;
pub mod locale;
pub mod look;
pub mod manifest;
pub mod msg;
pub mod names;
pub mod open;
pub mod openings;
pub mod people;
pub mod perm;
mod picker_frame;
pub mod places;
pub mod plan;
pub mod platform;
pub mod policy;
pub mod previous;
pub mod profile;
pub mod programs;
mod progress;
mod record;
mod relay;
pub mod revoked;
pub mod rightsfile;
pub mod service;
pub mod size;
pub mod sleep;
pub mod space;
pub mod spawn;
pub mod store;
mod timer;
mod unexpected;
pub mod unsaved;
pub mod version;
mod windows;

pub use error::{LaunchError, PackageError};
pub use launcher::Launcher;
