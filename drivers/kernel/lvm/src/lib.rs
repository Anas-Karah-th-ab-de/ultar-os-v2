//! # ultar-lvm - where a logical volume lies on the disk
//!
//! **Area:** drivers, kernel part. Ubuntu installs itself into an LVM2 volume group: the
//! partition holds no file system but a *physical volume*, and the system's file system lies in
//! a *logical volume* somewhere inside it. This crate reads what describes that, so the kernel
//! can show such a disk (read only, `kernel/ultar-kern/src/fs.rs`):
//!
//! * [`disk`]: the label of a physical volume and its metadata area (binary);
//! * [`text`]: the volume group as LVM writes it (text) and, from it, the pieces of every
//!   logical volume ([`Group`], [`Volume`], [`Piece`]).
//!
//! Format: LVM2 on-disk format as documented with the LVM2 sources (`lib/format_text`). Only
//! what is needed to *read* a plain volume is taken: pieces of type "striped" with one stripe
//! (LVM's name for a linear piece) and "linear". Mirrors, RAID, thin pools, snapshots and
//! caches are named but not mapped.
//!
//! Everything is `no_std` with `alloc`, without `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod disk;
pub mod text;

pub use text::{Group, Piece, Volume};
