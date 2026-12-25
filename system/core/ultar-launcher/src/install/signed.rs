//! Who signed a package: the system, a publisher the device trusts – or the device itself.

use super::MAX_PACKAGE;
use crate::config::Config;
use crate::error::PackageError;
use crate::profile::{ProfileName, LOCAL};
use std::path::{Path, PathBuf};
use ultar_pkg::{StreamLimits, StreamedPackage};

/// The key of an app made on this device (`launcher.install_made`, OFFEN-PLAN 11.13): the
/// App-Builder keeps the private half and signs what it builds. It is no trusted key: it verifies
/// the one package it is handed over with, as the publisher `local` – so the app is `local.<name>`
/// and nothing else –, and the launcher forgets it. The installed app remembers its signer like
/// every other: only a package of the same key updates it.
pub struct OwnKey(String);

impl OwnKey {
    /// The public key in hex; `None`: that is none.
    pub fn new(hex: &str) -> Option<OwnKey> {
        let digits = hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        digits.then(|| OwnKey(hex.to_owned()))
    }

    /// A key directory (as `ultar_pkg` reads it) with this key alone.
    fn directory(&self, config: &Config) -> Result<KeyDir, PackageError> {
        let dir = KeyDir(config.paths.state_dir.join("own-key"));
        let _ = std::fs::remove_dir_all(&dir.0);
        let file = dir.0.join(format!("{LOCAL}.ed25519"));
        std::fs::create_dir_all(&dir.0)
            .and_then(|()| std::fs::write(file, &self.0))
            .map_err(|_| PackageError::Read)?;
        Ok(dir)
    }
}

/// Goes with what is in it.
struct KeyDir(PathBuf);

impl Drop for KeyDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Verifies `package`: with `own` against that key alone, else against the system keys, then the
/// store keys. One pass over the file, which hashes the payload piece by piece (`watch` hears how
/// far). Nothing is unpacked here. A package of a revoked key is refused ([`crate::revoked`]).
pub(super) fn verify(
    config: &Config,
    package: &Path,
    own: Option<&OwnKey>,
    watch: ultar_pkg::Watch<'_>,
) -> Result<(StreamedPackage, ProfileName), PackageError> {
    let meta = std::fs::symlink_metadata(package).map_err(|_| PackageError::Read)?;
    if !meta.file_type().is_file() || meta.len() > MAX_PACKAGE {
        return Err(PackageError::Read);
    }
    let revoked = crate::revoked::current(config)?;
    let own = own.map(|key| key.directory(config)).transpose()?;
    let paths = &config.paths;
    let mut keys = Vec::new();
    let mut system_dirs = 0;
    if let Some(KeyDir(own)) = &own {
        keys.push(own.as_path());
    } else {
        keys.push(paths.system_keys.as_path());
        if let Some(image) = crate::image_keys::image_keys_for(&paths.apps, package) {
            keys.push(image);
        }
        system_dirs = keys.len();
        keys.push(paths.store_keys.as_path());
    }
    let limits = StreamLimits::up_to(MAX_PACKAGE);
    let opened = ultar_pkg::open_stream_revoked(package, &keys, limits, watch, &revoked);
    let (index, signed) = opened.map_err(|e| match e.as_str() {
        ultar_pkg::revoke::REVOKED => PackageError::Revoked,
        _ => PackageError::Signature,
    })?;
    // (this device makes apps, no language packs: those change every app's texts)
    if own.is_some() && crate::locale::package_of(&signed.manifest.bytes).is_some() {
        return Err(PackageError::Publisher);
    }
    let profile = match index < system_dirs {
        true => ProfileName::System,
        false => ProfileName::Standard,
    };
    Ok((signed, profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_64_hex_digits() {
        assert!(OwnKey::new(&"0a".repeat(32)).is_some());
        let (long, blank) = ("0a".repeat(33), format!("{}  ", "0a".repeat(31)));
        for text in ["", "0a", &"0g".repeat(32), &long, &blank] {
            assert!(OwnKey::new(text).is_none(), "{text}");
        }
    }
}
