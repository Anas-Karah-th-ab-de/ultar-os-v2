//! The signing keys: one per person, made at their first signature, kept in the service's
//! directory (`/data/ultar/docsign`, 0700, its user alone) as `<account>.sign` (svckit state
//! file: 0600, written atomically, checked). A damaged file is never replaced by a new key:
//! the person's signatures would silently change their key.

use crate::cert;
use p256::ecdsa::SigningKey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ultar_svckit::store::{self, StoreError};
use zeroize::Zeroize;

/// Longest account name (as the authentication service allows).
pub const MAX_ACCOUNT: usize = 32;
/// How often a random key is drawn before giving up (one draw in 2^32 is no valid scalar).
const DRAWS: usize = 4;

/// The file's content.
#[derive(Serialize, Deserialize)]
struct Stored {
    secret: Vec<u8>,
    certificate: Vec<u8>,
    name: String,
}

impl Drop for Stored {
    fn drop(&mut self) {
        self.secret.zeroize();
    }
}

/// A person's signing identity.
pub struct Identity {
    /// The private key (wiped when dropped).
    pub key: SigningKey,
    /// The self-signed certificate (DER).
    pub certificate: Vec<u8>,
    /// The name the certificate carries.
    pub name: String,
}

/// Why no identity could be had.
#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
    /// The account name is no safe file name.
    BadAccount,
    /// The file exists but is damaged (kept as it is).
    Damaged,
    /// No random bytes, or the file could not be written or read.
    Io,
}

/// An account name as the authentication service allows it: 1–32 bytes, a lower-case
/// letter first, then lower-case letters, digits, `-`, `_`, `.` – always a safe file name.
pub fn valid_account(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && name.len() <= MAX_ACCOUNT
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

/// The keys below one directory.
pub struct Keys {
    dir: PathBuf,
}

impl Keys {
    /// Keys are kept below `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, account: &str) -> Result<PathBuf, KeyError> {
        if valid_account(account) {
            Ok(self.dir.join(format!("{account}.sign")))
        } else {
            Err(KeyError::BadAccount)
        }
    }

    /// Deletes the key of a removed account: nobody signs in their name any more.
    pub fn forget(&self, account: &str) {
        if let Ok(file) = self.path(account) {
            let _ = std::fs::remove_file(file);
        }
    }

    /// The identity of `account`, `None` before the first signature.
    pub fn load(&self, account: &str) -> Result<Option<Identity>, KeyError> {
        let stored = match store::load::<Stored>(&self.path(account)?) {
            Ok(stored) => stored,
            Err(StoreError::Missing) => return Ok(None),
            Err(StoreError::Io(_)) => return Err(KeyError::Io),
            Err(_) => return Err(KeyError::Damaged),
        };
        let key = <[u8; 32]>::try_from(stored.secret.as_slice())
            .ok()
            .and_then(|bytes| SigningKey::from_bytes(&bytes.into()).ok())
            .ok_or(KeyError::Damaged)?;
        cert::parts(&stored.certificate).ok_or(KeyError::Damaged)?;
        Ok(Some(Identity {
            key,
            certificate: stored.certificate.clone(),
            name: stored.name.clone(),
        }))
    }

    /// Makes the identity of `account` in the name `name` (`now`: seconds since 1970) and
    /// keeps it; an existing file is never replaced.
    pub fn create(&self, account: &str, name: &str, now: u64) -> Result<Identity, KeyError> {
        let path = self.path(account)?;
        if path.exists() {
            return Err(KeyError::Damaged);
        }
        let key = draw_key()?;
        let mut serial = [0u8; cert::SERIAL_LEN];
        getrandom::getrandom(&mut serial).map_err(|_| KeyError::Io)?;
        let name = cert::common_name(name);
        let certificate = cert::make(&key, &name, &serial, now);
        let stored = Stored {
            secret: key.to_bytes().to_vec(),
            certificate: certificate.clone(),
            name: name.clone(),
        };
        store::save(&path, &stored).map_err(|_| KeyError::Io)?;
        Ok(Identity {
            key,
            certificate,
            name,
        })
    }
}

/// A new private key from the system's random source.
fn draw_key() -> Result<SigningKey, KeyError> {
    for _ in 0..DRAWS {
        let mut bytes = [0u8; 32];
        getrandom::getrandom(&mut bytes).map_err(|_| KeyError::Io)?;
        let key = SigningKey::from_bytes(&bytes.into());
        bytes.zeroize();
        if let Ok(key) = key {
            return Ok(key);
        }
    }
    Err(KeyError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("docsign-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn account_names_are_safe_file_names() {
        assert!(valid_account("anas") && valid_account("a.b-c_9"));
        for bad in [
            "",
            ".",
            "..",
            "../x",
            "Anas",
            "9a",
            "a b",
            "a/b",
            "ä",
            &"a".repeat(33),
        ] {
            assert!(!valid_account(bad), "{bad}");
        }
    }

    #[test]
    fn a_key_is_made_once_kept_private_and_read_back() {
        let dir = scratch("keep");
        let keys = Keys::new(dir.clone());
        assert_eq!(keys.load("anas").map(|i| i.is_none()), Ok(true));
        let made = keys.create("anas", "Anas Kara", 1_796_947_199).unwrap();
        let file = dir.join("anas.sign");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let back = keys.load("anas").unwrap().unwrap();
        assert_eq!(back.key.to_bytes(), made.key.to_bytes());
        assert_eq!((back.certificate, back.name), (made.certificate, made.name));
        assert!(keys.create("anas", "Other", 0).is_err(), "never replaced");
        let other = keys.create("lina", "Lina", 0).unwrap();
        assert_ne!(other.key.to_bytes(), made.key.to_bytes());
        assert_eq!(
            keys.create("../anas", "x", 0).err(),
            Some(KeyError::BadAccount)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_is_reported_and_kept() {
        let dir = scratch("damaged");
        let keys = Keys::new(dir.clone());
        keys.create("anas", "Anas", 0).unwrap();
        let file = dir.join("anas.sign");
        let mut bytes = std::fs::read(&file).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(keys.load("anas").err(), Some(KeyError::Damaged));
        assert!(keys.create("anas", "Anas", 0).is_err());
        assert_eq!(
            std::fs::read(&file).unwrap(),
            bytes,
            "left for a person to look at"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
