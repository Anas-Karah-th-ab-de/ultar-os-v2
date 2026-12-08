//! Revoked keys (B-06, server/ultar-signd/SIGNING.md §5): a package signed by a revoked key is
//! not installed, and an installed app whose signer is revoked does not start.
//!
//! The list in force is [`ultar_pkg::revoke`]'s: the image's `revoked.list` in the store-keys
//! directory, and the signed list kept in the launcher's state (`<state_dir>/revoked.list`),
//! verified against the system keys. Before every installation and start a signed list the
//! Store published (`<publish_root>/store/ultar-revoked.list` and `.sig`) is taken over if it
//! verifies and is newer ([`ultar_pkg::revoke::adopt`]); one that is not changes nothing.
//! A list in force that cannot be read or does not verify any more refuses everything
//! ([`PackageError::RevocationList`], fail closed).

use crate::config::Config;
use crate::error::PackageError;
use std::path::PathBuf;
use ultar_pkg::revoke;
use ultar_pkg::Revocations;

/// The app whose publish directory may hold a newer list (`publishers` in launcher.toml).
pub const PUBLISHER: &str = "store";
/// Name of the list in force in the state directory.
pub const STATE_FILE: &str = "revoked.list";

/// Where the list in force is kept.
pub fn stored(config: &Config) -> PathBuf {
    config.paths.state_dir.join(STATE_FILE)
}

/// The revoked keys in force, after taking over a newer list the Store published.
pub fn current(config: &Config) -> Result<Revocations, PackageError> {
    let paths = &config.paths;
    let base = paths.store_keys.join(revoke::BASE_FILE);
    let stored = stored(config);
    if let Some(publish) = &paths.apps.publish_root {
        // a list that does not verify or is older is ignored: the list in force stays
        let _ =
            revoke::adopt_from_dir(&publish.join(PUBLISHER), &base, &stored, &paths.system_keys);
    }
    revoke::load(&base, &stored, &paths.system_keys).map_err(|_| PackageError::RevocationList)
}

/// Whether the app recorded with `signer` (full key identity, or a short id of an older state
/// file) may start.
pub fn may_start(config: &Config, signer: &str) -> Result<(), PackageError> {
    if current(config)?.revokes_fingerprint(signer) {
        return Err(PackageError::Revoked);
    }
    Ok(())
}
