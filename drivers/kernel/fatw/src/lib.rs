//! Writing FAT16/FAT32 and exFAT volumes, as pure logic for the Ultar kernel (OFFEN-PLAN 9.10c).
//!
//! A stick or card from a camera, a phone or Windows is written here: whole files, folders,
//! removing and renaming. The kernel hands a [`Dev`] (the partition, read and written in whole
//! sectors) and keeps the opened volume ([`Fat`], [`ExFat`]) while the drive is mounted.
//!
//! **A hard stop never leaves a broken volume behind.** Every change marks the volume dirty
//! first (FAT: the boot sector's dirty bit, exFAT: `VolumeDirty`), then writes in an order in
//! which each step leaves a volume that is whole, only possibly with clusters that nothing
//! names: the data, then the cluster chain (all copies of the table), then the one directory
//! entry that names it, then the old chain is freed; the volume is marked clean at the end.
//! What is renamed has its new name before the old one goes.
//! Mounting a volume that is still marked dirty runs [`Fat::repair`] / [`ExFat::repair`] first:
//! orphaned name entries are dropped, and one of two names for the same file, chains are cut to
//! what their entries name, clusters nothing names are freed, all table copies (exFAT: the
//! allocation bitmap) are written anew.
//! Afterwards `fsck.fat` / `fsck.exfat` find nothing (tests: `tests/`).
//!
//! Every byte of the volume is hostile input: cluster numbers are checked against the volume,
//! chains and folders are bounded, and nothing here panics on what a disk says.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

mod common;
mod exfat;
mod exfat_dir;
mod exfat_ops;
mod exfat_repair;
mod fat;
mod fat_dir;
mod fat_ops;
mod fat_repair;
mod grow;
mod name;
mod reading;
mod table;
mod times;

pub use common::{Dev, Error};
pub use exfat::ExFat;
pub use fat::Fat;
pub use reading::Reading;
pub use times::{Item, Ns, Times};

/// Largest table kept in memory (bytes of cluster entries): a volume with a larger table is
/// mounted read-only by the kernel (a 64 GiB stick with 32 KiB clusters needs 8 MiB).
pub const MAX_TABLE: u64 = 64 << 20;

#[cfg(test)]
mod tests;
