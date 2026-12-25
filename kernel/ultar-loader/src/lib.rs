//! # ultar-loader – the A/B start stage of Ultar OS
//!
//! **Area:** kernel (start chain). The firmware starts this small UEFI program from
//! `ULTAR-EFI` (`\EFI\BOOT\BOOTX64.EFI`). It reads the slot table from `ULTAR-BOOTCTL`, takes
//! the start decision of `ultar_slots::table::select` (boot counter, automatic fallback),
//! stores that decision durably (write + flush) **before** anything else happens, then loads the
//! kernel image of the chosen slot from `ultar-kernel-<slot>` and starts it with the load
//! options `ultar.slot=<a|b>` (+ `ultar.trial=1` for a counted attempt).
//!
//! Every image it starts – the slot's kernel and `\EFI\ULTAR\RESCUE.EFI` – must carry a valid
//! start-image signature ([`sig`], `ultar_verity::kernsig`) whose certificate chains to a built-in
//! root; it is checked on the bytes in memory that the firmware then gets. An image that fails is
//! not started: a trial spends its attempt, a regular start goes to the other slot (if that one is
//! confirmed), then to the rescue image, then back to the firmware.
//! A slot kernel must also not be older than the rollback floor ([`floor`], a boot-services-only
//! UEFI variable the loader raises itself when it starts a confirmed newer release), anchored in
//! the TPM when there is one ([`anchor`], [`tpm`]); `RESCUE.EFI` must not be older than its own
//! floor ([`rescue`]).
//! With a TPM it measures into PCR 9 what it starts: the slot table's entry, the verity root of the
//! slot record, the image and the load options ([`measure`], B-09).
//!
//! This library is the whole decision logic over a [`disk::Disk`] and is tested on the host;
//! `main.rs` only binds it to UEFI (Block I/O, `LoadImage`, `StartImage`). The slot table,
//! the decision and the write placement are the same code the updater uses (`ultar-slots`).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

pub mod anchor;
pub mod boot;
pub mod disk;
pub mod floor;
pub mod idkey;
pub mod image;
pub mod measure;
pub mod msg;
/// The lines of the floor anchor and the rescue floor (a message file of their own).
#[path = "msg/anker.rs"]
pub mod msg_anker;
#[path = "msg/seal.rs"]
pub mod msg_seal;
pub mod rescue;
pub mod schalter;
pub mod seal;
pub mod sig;
pub mod tpm;
pub use ultar_verity::pe;
