//! `ultar-folderwatch` – the folder watch of Ultar OS (area 4, system services; OFFEN-PLAN 5.10).
//!
//! Settings asks it to watch a folder the person chose in the system picker (`folders.watch`); it
//! answers an id. Every few seconds it lists the names in each watched folder – names only, never
//! a file's content, never into a folder below, never through a link – and when a new name
//! appeared it publishes `folders.added` with **the id alone**. The helper follows that topic to
//! start the routines of the folder; it never learns the path or a name.
//!
//! Only folders below the configured roots (the person's file areas) are watched; the folder and
//! every part of its path must be a real folder, not a link. What is watched is kept in one checked
//! file, so it survives a restart.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod service;
pub mod watch;

pub use service::FolderWatch;
