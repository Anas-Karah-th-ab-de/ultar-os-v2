//! `ultar-volumed` – the removable-drive service of Ultar OS (area 4, system services).
//!
//! Looks for partitions of removable disks with FAT, exFAT or ext4 every 2 s (HAL
//! [`ultar_hal_linux::block`]) and mounts them for the person in front (`session.state`,
//! their id from `account.users`) below `<media>/<name>/<label>` with
//! `nosuid,nodev,noexec`; FAT/exFAT files belong to that person only (`0077` masks).
//! `volumes.state` (retained) lists the drives of the person in front;
//! `volumes.eject` (the shell's drive tile) unmounts – refused while files are open – so
//! the drive can be pulled out; until it is, `volumes.state` lists it as `ejected` and
//! `volumes.mount` (the Drives app's "Mount") mounts it again at the same place. A pulled
//! drive is detached at once. Needs the kernel right `mount`; without it nothing is mounted
//! and nothing is shown.
//!
//! The partitions of other systems on the disks built into the computer (another Linux:
//! ext4; Windows: NTFS where the kernel reads it, FAT, exFAT) are mounted the same way,
//! always **read-only** and without asking, and listed as `internal`; "eject" takes such a
//! partition out of the list until it is mounted again or the service starts again.
//!
//! An encrypted drive (LUKS) is opened with the password the person types into the system
//! dialog, at once when it is put in or with `volumes.unlock`; an encrypted partition of
//! another system only with `volumes.unlock`, read-only. `volumes.format` encrypts a drive when
//! it is asked to, and destroys the keys of one that was encrypted (OFFEN-PLAN 9.9b, 9.6a;
//! docs/integration/volumes-crypt.md).
//!
//! `volumes.disks` lists the disks as a whole – partitions, state, ways to erase them – and
//! `volumes.disk_change` changes one: only after an administrator confirmed exactly that change in
//! the system dialog, and never the disk the system lies on (OFFEN-PLAN 9.9a, 9.9c, 9.13;
//! docs/integration/volumes-disks.md).
//!
//! It runs only while it is needed ([`rest`]): a drive that can be pulled out is there, or
//! somebody just called, signed in or put a drive in.
//!
//! It follows the Storage page settings (`settings.get` at start, `settings.changed` at
//! runtime): `storage.low_space_percent` warns once when the data partition runs low and
//! `storage.automount` off offers a drive with a "Mount" button instead of mounting it.
//! The downloads clean-up (`storage.clean_downloads`, `_days`) is the launcher's: it owns
//! the person's file areas, while this service handles untrusted USB file systems and must
//! not reach them. `storage.trim` and `storage.clean_old_updates` are not followed (nothing
//! here can put them into effect; docs/archiv/integration/settings-wiring.md says why).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod crypt;
pub mod disk_job;
mod disk_plan;
pub mod disks;
pub mod exfat;
pub mod ext4;
mod follow;
pub mod format;
pub mod format_job;
pub mod growth;
pub mod health;
pub mod jobs;
mod kernel_drives;
mod offer;
mod places;
mod present;
mod remount;
mod rest;
pub mod service;
pub mod settings;
mod state;
pub mod table;
mod unlock;
pub mod window;

pub use service::{space_of, VolumeService};
pub use settings::StorageSettings;
