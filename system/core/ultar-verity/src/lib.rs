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
//! * [`policy`] – the start decision: verified, unverified (laboratory build only) or refused;
//! * [`kernsig`] – the signature of a start image (slot kernel, `RESCUE.EFI`) that the A/B loader
//!   checks before it starts the image (`docs/archiv/integration/boot-ab.md`), its certificate chain
//!   ([`kerncert`]: root → subkey, roles, version range, revocation), and [`pe`], the image length
//!   from the PE headers. Both need no allocation: the loader (`kernel/ultar-loader`) uses this crate
//!   without the default feature `alloc`.
//!
//! Layout of a system partition with verity (docs/archiv/integration/verity-start.md):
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

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "alloc")]
pub mod area;
#[cfg(feature = "alloc")]
pub mod cache;
#[cfg(feature = "alloc")]
pub mod conf;
#[cfg(feature = "alloc")]
pub mod floor;
pub mod hex;
pub mod kerncert;
pub mod kernsig;
pub mod pe;
#[cfg(feature = "alloc")]
pub mod policy;
#[cfg(feature = "alloc")]
pub mod sign;
#[cfg(feature = "alloc")]
pub mod tree;

/// Release key: the file that already carries the update key (the verity signature; private half on
/// the release server). The start-image signature has its own roots ([`BOOT_ROOTS`]).
#[cfg(feature = "alloc")]
pub(crate) const RELEASE_KEYS: &str =
    include_str!("../../../../rootfs/etc/ultar/update-keys/km-code-craft.ed25519");
/// Roots of the start chain (`kernsig`, `kerncert`): public keys, one per line. For now the release
/// key; the owner's offline root replaces it (docs/archiv/integration/secure-boot.md, key ceremony).
pub(crate) const BOOT_ROOTS: &str = include_str!("../../ultar-secure/keys/boot-root.ed25519");
/// Revoked key ids of the start chain (subkeys or roots; empty at first).
pub(crate) const BOOT_REVOKED: &str = include_str!("../../ultar-secure/keys/boot-revoked.keyids");
/// DEVELOPMENT KEY – its secret half is open in the repository (`ultar-secure/keys/verity-dev.secret`).
pub(crate) const LAB_KEYS: &str = include_str!("../../ultar-secure/keys/verity-dev.ed25519");

/// SHA-256 of `salt` followed by `data` (dm-verity format 1: the salt comes first).
pub fn digest(salt: &[u8], data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(salt);
    h.update(data);
    h.finalize().into()
}

#[cfg(all(test, feature = "alloc"))]
mod tests;
