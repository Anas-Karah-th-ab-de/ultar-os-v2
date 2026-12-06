//! # ultar-verity – verified start of the Ultar kernel
//!
//! **Area:** system core (area 3). One `no_std` source for the kernel (`kernel/ultar-kern`,
//! `verity.rs`) and the build tool `uverity-mk` (feature `werkzeug`):
//!
//! * [`tree`] – the hash tree in dm-verity format 1 (SHA-256, 4 KiB data and hash blocks, salt
//!   in front of every hashed block, top level first, no superblock) and [`tree::Verifier`], which
//!   checks data blocks lazily and keeps the hash blocks it has proved;
//! * [`cache`] – the data blocks already checked ([`cache::DataCache`]), so a file read again
//!   (every `execve` reads the whole program) is neither read nor hashed a second time;
//! * [`area`] – where the verity area lies: right behind the ext4 file system of the system
//!   image (its size comes from the ext4 superblock), a 16 KiB header with `verity.conf` and its
//!   signature, then the hash tree;
//! * [`conf`] – the keys of `verity.conf` the kernel needs (root hash, salt, sizes, version);
//! * [`sign`] – the signed envelope `UVR1` of `ultar-secure` (same format, same domain, same keys:
//!   `uverity-sign` and `sign-verity.sh` on the release server make it);
//! * [`floor`] – the updater's rollback floor (`<state_dir>/state/rollback.a|b`);
//! * [`policy`] – the start decision: verified, unverified (laboratory build only) or refused.
//!
//! Layout of a system partition with verity (docs/integration/verity-start.md):
//!
//! ```text
//! 0 ............ ext4 file system (data blocks, 4 KiB each; the image is padded to 4 KiB)
//! D ............ header (16 KiB): "UVH1", lengths, verity.conf, verity.sig (empty until signed)
//! D + 16 KiB ... hash tree (hash_offset in verity.conf)
//! ```
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![warn(missing_docs)]

extern crate alloc;

pub mod area;
pub mod cache;
pub mod conf;
pub mod floor;
pub mod hex;
pub mod policy;
pub mod sign;
pub mod tree;

/// SHA-256 of `salt` followed by `data` (dm-verity format 1: the salt comes first).
pub fn digest(salt: &[u8], data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(salt);
    h.update(data);
    h.finalize().into()
}

#[cfg(test)]
mod tests;
