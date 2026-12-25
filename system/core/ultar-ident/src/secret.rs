//! The random secret of an installation; every identifier is derived from it.
//!
//! A file with it is private to its owner (`0600`, folder `0700`) or, from [`Secret::hand_out`],
//! also readable by one group (`0640`): the group `ident` of the app launcher, which derives the
//! per-app ids. Never writable by the group, never readable by others. How it lies on the disk:
//! [`crate::rest`].

use crate::durable;
use hmac::digest::KeyInit;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Length of the secret in bytes.
pub const SECRET_BYTES: usize = 32;
/// Mode of the secret handed out to one group ([`Secret::hand_out`]).
pub const SHARED_MODE: u32 = 0o640;
/// Permission bits a secret file must not have: none for others, no write or run for the group.
const FORBIDDEN_BITS: u32 = 0o037;

/// 32 random bytes, created once per installation. Never leaves the device.
pub struct Secret([u8; SECRET_BYTES]);

impl Secret {
    /// A secret from known bytes (tests, migration).
    pub fn from_bytes(bytes: [u8; SECRET_BYTES]) -> Self {
        Self(bytes)
    }

    /// A new random secret from the operating system.
    pub fn generate() -> io::Result<Self> {
        let mut bytes = [0u8; SECRET_BYTES];
        getrandom::getrandom(&mut bytes).map_err(io::Error::other)?;
        Ok(Self(bytes))
    }

    pub(crate) fn bytes(&self) -> &[u8; SECRET_BYTES] {
        &self.0
    }

    /// Reads the secret at `path`; refuses a file that others may read or the group may change.
    pub fn load(path: &Path) -> io::Result<Self> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.file_type().is_file() || meta.len() != SECRET_BYTES as u64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "secret: not a 32-byte file",
            ));
        }
        if meta.permissions().mode() & FORBIDDEN_BITS != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "secret: readable by others",
            ));
        }
        let mut bytes = [0u8; SECRET_BYTES];
        fs::File::open(path)?.read_exact(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// Reads the secret at `path`, or creates it (mode 0600, folder 0700) when there is none.
    /// Two concurrent first calls end with one secret: the file is created exclusively.
    pub fn load_or_create(path: &Path) -> io::Result<Self> {
        match Self::load(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            other => return other,
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        let secret = Self::generate()?;
        let tmp = path.with_extension("new");
        let _ = fs::remove_file(&tmp);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(&secret.0)?;
        file.sync_all()?;
        match fs::hard_link(&tmp, path) {
            Ok(()) => {
                fs::remove_file(&tmp)?;
                durable::settle(path)?;
                Ok(secret)
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                fs::remove_file(&tmp)?;
                Self::load(path)
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// Writes a copy for this start to `path` (in `/run`): private, or with `gid` readable by that
    /// group (`0640`). The caller must be a member of `gid`.
    pub fn hand_out(&self, path: &Path, gid: Option<u32>) -> io::Result<()> {
        let tmp = path.with_extension("new");
        let _ = fs::remove_file(&tmp);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(&self.0)?;
        if let Some(gid) = gid {
            std::os::unix::fs::fchown(&file, None, Some(gid))?;
            file.set_permissions(fs::Permissions::from_mode(SHARED_MODE))?;
        }
        fs::rename(&tmp, path)
    }

    /// HMAC-SHA256 under the secret over `label ‖ 0x00 ‖ data`; labels separate the purposes.
    pub fn derive(&self, label: &str, data: &[u8]) -> [u8; 32] {
        // HMAC pads a short key with zeros to the block size (RFC 2104): same result as the
        // 32-byte key, without a fallible constructor.
        let mut key = [0u8; 64];
        key[..SECRET_BYTES].copy_from_slice(&self.0);
        let mut mac = <Hmac<Sha256> as KeyInit>::new(&key.into());
        key.fill(0);
        mac.update(label.as_bytes());
        mac.update(&[0]);
        mac.update(data);
        mac.finalize().into_bytes().into()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn created_once_private_and_stable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ident/secret");
        let a = Secret::load_or_create(&path).unwrap();
        let b = Secret::load_or_create(&path).unwrap();
        assert_eq!(a.derive("t", b""), b.derive("t", b""));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!path.with_extension("new").exists());
    }

    #[test]
    fn refuses_a_file_others_can_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        fs::write(&path, [7u8; 32]).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            Secret::load(&path).err().unwrap().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn handed_out_to_one_group_but_never_to_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        let a = Secret::generate().unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        a.hand_out(&path, None).unwrap();
        assert_eq!(mode(&path), 0o600);
        // the caller's own group: no privilege needed; a second start replaces the first copy
        let gid = fs::metadata(&path).unwrap().gid();
        a.hand_out(&path, Some(gid)).unwrap();
        assert_eq!(mode(&path), 0o640);
        assert!(!path.with_extension("new").exists());
        let b = Secret::load(&path).unwrap();
        assert_eq!(a.derive("t", b""), b.derive("t", b""));
        // writable by the group or readable by others: refused
        for bad in [0o660, 0o644, 0o604, 0o650] {
            fs::set_permissions(&path, fs::Permissions::from_mode(bad)).unwrap();
            assert_eq!(
                Secret::load(&path).err().unwrap().kind(),
                io::ErrorKind::PermissionDenied,
                "{bad:o}"
            );
        }
    }

    #[test]
    fn labels_separate_purposes() {
        let s = Secret::from_bytes([1; 32]);
        assert_ne!(s.derive("a", b"bc"), s.derive("ab", b"c"));
    }
}
