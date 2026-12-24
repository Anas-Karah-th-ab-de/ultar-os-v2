//! Update trust keys: the set burned into the system image, and rotations accepted since.
//!
//! The update keys are separate from the app-package keys. A rotation replaces the whole set and
//! must be signed by a key of the set in force; its serial only grows (see
//! `docs/archiv/SYSTEM-UPDATE.md` §2.3).
//!
//! **Offline root (OFFEN-PLAN 7.34 b).** An image may name the root of the start chain in the directory
//! [`ROOT_DIR`] beside its update keys. A rotation is then also accepted from that root (own domain,
//! [`sign::KEYS_ROOT_DOMAIN`], same document): it replaces an update key that was lost or stolen. With the file
//! [`ROOT_ONLY`] in it, *only* the root rotates – whoever has the update key can no longer replace
//! the set. Neither exists in an image before the owner's ceremony; the second one is a decision of its own.
//!
//! What older images on the same device see stays as they wrote it: links from the first one of the root on
//! are kept in files of their own (`trust/chain-wurzel`, `state/keyserial-wurzel`), so an updater that knows no
//! root (a fall-back to 0.9.9) still opens its `trust/chain` and works with the set it knew. In a bundle for
//! both, the link signed by the old update key comes first and the root's, with the same serial, second:
//! old devices take the first and pass over the second (its serial is not newer).

use crate::error::{Malformed, UpdateError};
use crate::fsutil::{read_bounded, write_atomic};
use crate::monotonic::MonotonicStore;
use crate::sign::{self, key_id, Envelope, PublicKey, KEYS_DOMAIN, KEYS_MAGIC, KEYS_ROOT_DOMAIN};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Most keys in a set.
pub const MAX_KEYS: usize = 8;
/// Largest rotation body in bytes.
pub const MAX_ROTATION: usize = 1024;
/// Most rotations kept on the device. When the chain is full, the links that the burned-in key
/// set of the running image already covers (serial not above the burned-in serial) are dropped
/// to make room; only if none can be dropped is a further rotation refused.
pub const MAX_CHAIN: usize = 64;
const MAX_CHAIN_BYTES: u64 = (MAX_CHAIN * (MAX_ROTATION + sign::ENVELOPE_OVERHEAD)) as u64;
const MAX_KEY_FILE: u64 = 4096;
const HEADER: &str = "ultar-update-keys 1";
/// File-name ending of public key files in the burned-in directory.
pub const KEY_FILE_SUFFIX: &str = ".ed25519";

/// Directory below the burned-in key directory with the public key(s) of the offline root.
pub const ROOT_DIR: &str = "wurzel";
/// File in [`ROOT_DIR`]: only the root rotates the update keys.
pub const ROOT_ONLY: &str = "pflicht";

/// A set of trusted public keys with its serial.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeySet {
    /// Serial of the set; a larger serial replaces a smaller one.
    pub serial: u64,
    /// The keys, sorted and unique.
    pub keys: Vec<PublicKey>,
}

/// A key rotation document: the complete new set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rotation {
    /// The new set.
    pub set: KeySet,
    /// When it was signed (seconds since 1970).
    pub created: u64,
}

fn key_from_hex(text: &str) -> Option<PublicKey> {
    let mut key = [0u8; 32];
    hex::decode_to_slice(text, &mut key).ok()?;
    Some(key)
}

impl Rotation {
    /// The canonical bytes. Fails for an empty, oversized, unsorted or duplicate key list.
    pub fn encode(&self) -> Result<Vec<u8>, Malformed> {
        let keys = &self.set.keys;
        let sorted = keys.windows(2).all(|w| w[0] < w[1]);
        if keys.is_empty() || keys.len() > MAX_KEYS || !sorted {
            return Err(Malformed::Field);
        }
        let mut out = format!(
            "{HEADER}\nserial={}\ncreated={}\n",
            self.set.serial, self.created
        );
        for key in keys {
            let _ = writeln!(out, "key={}", hex::encode(key));
        }
        Ok(out.into_bytes())
    }

    /// Parses canonical rotation bytes (parse, encode again, compare).
    pub fn parse(bytes: &[u8]) -> Result<Self, Malformed> {
        if bytes.len() > MAX_ROTATION {
            return Err(Malformed::Length);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Malformed::Text)?;
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(Malformed::Magic);
        }
        let mut number = |name: &str| -> Result<u64, Malformed> {
            let line = lines.next().ok_or(Malformed::Text)?;
            let value = line.strip_prefix(name).ok_or(Malformed::Text)?;
            value.parse().map_err(|_| Malformed::Field)
        };
        let serial = number("serial=")?;
        let created = number("created=")?;
        let mut keys = Vec::new();
        for line in lines {
            let hex = line.strip_prefix("key=").ok_or(Malformed::Text)?;
            if keys.len() == MAX_KEYS {
                return Err(Malformed::Length);
            }
            keys.push(key_from_hex(hex).ok_or(Malformed::Field)?);
        }
        let rotation = Self {
            set: KeySet { serial, keys },
            created,
        };
        if rotation.encode()? != bytes {
            return Err(Malformed::Text);
        }
        Ok(rotation)
    }

    /// Signs the rotation as the offline root (`uupdate-sign rotate --wurzel`).
    pub fn sign_as_root(&self, key: &ultar_signer::Ed25519Key) -> Result<Vec<u8>, UpdateError> {
        self.sealed(KEYS_ROOT_DOMAIN, key)
    }

    /// Signs the rotation with `secret` (which must belong to the set in force on the devices).
    pub fn sign(&self, secret: &[u8; 32]) -> Result<Vec<u8>, Malformed> {
        sign::seal(&KEYS_MAGIC, KEYS_DOMAIN, &self.encode()?, secret).ok_or(Malformed::Length)
    }

    /// [`Rotation::sign`] by a key the signer program holds (`ext:<name>`, docs/archiv/integration/delivery.md).
    pub fn sign_with(&self, key: &ultar_signer::Ed25519Key) -> Result<Vec<u8>, UpdateError> {
        self.sealed(KEYS_DOMAIN, key)
    }

    fn sealed(
        &self,
        domain: &[u8],
        key: &ultar_signer::Ed25519Key,
    ) -> Result<Vec<u8>, UpdateError> {
        sign::seal_with(&KEYS_MAGIC, domain, &self.encode()?, &key.public(), |m| {
            key.sign(m)
        })
        .map_err(|e| UpdateError::Io(std::io::Error::other(e.to_string())))?
        .ok_or(UpdateError::Malformed(Malformed::Length))
    }
}

/// Reads one key file: a hex key per line; empty lines and `#` comments are skipped.
/// Any other line is an error (a damaged trust file must not silently shrink the set).
pub fn read_key_file(path: &Path) -> Result<Vec<PublicKey>, UpdateError> {
    let bytes = read_bounded(path, MAX_KEY_FILE)
        .map_err(|_| UpdateError::Malformed(Malformed::Length))?
        .ok_or(UpdateError::Malformed(Malformed::Length))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| Malformed::Text)?;
    let mut keys = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        keys.push(key_from_hex(line).ok_or(Malformed::Field)?);
    }
    Ok(keys)
}

/// Reads a secret key file: 64 hex characters (the 32-byte seed), surrounding space ignored.
pub fn read_secret_file(path: &Path) -> Result<[u8; 32], UpdateError> {
    Ok(read_key_file(path)?
        .first()
        .copied()
        .ok_or(Malformed::Field)?)
}

/// Loads the burned-in set from `dir`: every `*.ed25519` file, plus the optional file `serial`.
/// A directory that does not exist gives an empty set (nothing will verify).
pub fn load_burned(dir: &Path) -> Result<KeySet, UpdateError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(KeySet::default()),
        Err(e) => return Err(e.into()),
    };
    let mut keys = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.ends_with(KEY_FILE_SUFFIX) {
            keys.extend(read_key_file(&path)?);
        }
    }
    keys.sort_unstable();
    keys.dedup();
    if keys.len() > MAX_KEYS {
        return Err(Malformed::Length.into());
    }
    let serial = match read_bounded(&dir.join("serial"), 32)? {
        None => 0,
        Some(bytes) => std::str::from_utf8(&bytes)
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .ok_or(Malformed::Field)?,
    };
    Ok(KeySet { serial, keys })
}

fn link_serial(link: &[u8]) -> Option<u64> {
    let envelope = sign::open(&KEYS_MAGIC, link, MAX_ROTATION).ok()?;
    Some(Rotation::parse(envelope.body).ok()?.set.serial)
}

/// Accepted rotations in a file, with the serial they must at least reach.
#[derive(Debug)]
struct Chain {
    path: PathBuf,
    serial: MonotonicStore,
    links: Vec<Vec<u8>>,
}

impl Chain {
    /// `trust/<chain>` and `state/<serial>.a|b` below `state_dir`, unread.
    fn new(state_dir: &Path, chain: &str, serial: &str) -> Self {
        Self {
            path: state_dir.join("trust").join(chain),
            serial: MonotonicStore::new(&state_dir.join("state"), serial),
            links: Vec::new(),
        }
    }

    /// Reads the stored links and applies them to `current`, each checked by `verify`; a chain that is
    /// damaged or shorter than its serial is [`UpdateError::StateCorrupt`].
    fn replay(
        &mut self,
        current: &mut KeySet,
        verify: impl Fn(&Envelope<'_>, &KeySet) -> Result<(), UpdateError>,
    ) -> Result<(), UpdateError> {
        let stored = read_bounded(&self.path, MAX_CHAIN_BYTES)
            .map_err(|_| UpdateError::StateCorrupt)?
            .unwrap_or_default();
        let mut rest = stored.as_slice();
        while !rest.is_empty() {
            let envelope = sign::open(&KEYS_MAGIC, rest, MAX_ROTATION)
                .map_err(|_| UpdateError::StateCorrupt)?;
            let rotation = Rotation::parse(envelope.body).map_err(|_| UpdateError::StateCorrupt)?;
            if rotation.set.serial > current.serial {
                verify(&envelope, current).map_err(|_| UpdateError::StateCorrupt)?;
                *current = rotation.set;
            }
            self.links.push(rest[..envelope.len].to_vec());
            rest = &rest[envelope.len..];
        }
        if current.serial < self.serial.get()? {
            return Err(UpdateError::StateCorrupt);
        }
        Ok(())
    }

    /// Stores one more link, then raises the serial.
    fn push(&mut self, signed: &[u8], serial: u64, burned: u64) -> Result<(), UpdateError> {
        let mut links = self.links.clone();
        if links.len() >= MAX_CHAIN {
            // Full: links the running image's own key set makes unnecessary can go. (They
            // are kept as long as there is room, so that a fall-back to an older image with
            // an older burned-in set still finds its way through the chain.)
            links.retain(|link| link_serial(link).is_some_and(|serial| serial > burned));
        }
        if links.len() >= MAX_CHAIN {
            return Err(UpdateError::RotationRefused);
        }
        links.push(signed.to_vec());
        write_atomic(&self.path, &links.concat())?;
        self.serial.raise(serial)?;
        self.links = links;
        Ok(())
    }
}

/// The trust state of the device: burned-in keys plus the verified chain of rotations.
#[derive(Debug)]
pub struct TrustStore {
    /// Signed by a key in force; the only chain an updater without a root knows.
    chain: Chain,
    /// From the first link of the offline root on.
    root_chain: Chain,
    /// Public keys of the offline root (empty: this image names none).
    roots: Vec<PublicKey>,
    /// Only the root rotates.
    root_only: bool,
    current: KeySet,
    burned_serial: u64,
}

impl TrustStore {
    /// Opens the trust state. `burned_dir` is the read-only key directory of the system image,
    /// `state_dir` the updater's state directory. The stored chain is verified link by link;
    /// a chain that is damaged or shorter than the stored serial is
    /// [`UpdateError::StateCorrupt`].
    pub fn open(burned_dir: &Path, state_dir: &Path) -> Result<Self, UpdateError> {
        let mut current = load_burned(burned_dir)?;
        let burned_serial = current.serial;
        let root_dir = burned_dir.join(ROOT_DIR);
        let roots = load_burned(&root_dir)?.keys;
        let root_only = root_dir.join(ROOT_ONLY).exists();
        if root_only && roots.is_empty() {
            // "only the root" without a root would mean "nobody": a damaged image, not a policy
            return Err(Malformed::Field.into());
        }
        let mut chain = Chain::new(state_dir, "chain", "keyserial");
        chain.replay(&mut current, |link, set| {
            link.verify(KEYS_DOMAIN, &set.keys)
        })?;
        let mut root_chain = Chain::new(state_dir, "chain-wurzel", "keyserial-wurzel");
        if !roots.is_empty() {
            // The first link here is the root's: it replaces the whole set, whatever `chain` says – also
            // what an older image without the root took from a stolen update key after a fall-back.
            let mut by_root = load_burned(burned_dir)?;
            root_chain.replay(&mut by_root, |link, set| {
                check(link, &roots, set).map(|_| ())
            })?;
            if !root_chain.links.is_empty() {
                current = by_root;
            }
        }
        Ok(Self {
            chain,
            root_chain,
            roots,
            root_only,
            current,
            burned_serial,
        })
    }

    /// The keys in force.
    pub fn keys(&self) -> &[PublicKey] {
        &self.current.keys
    }

    /// Serial of the set in force.
    pub fn serial(&self) -> u64 {
        self.current.serial
    }

    /// Offers a signed rotation. `Ok(true)`: verified, stored and in force. `Ok(false)`: its
    /// serial is not newer than the set in force, nothing changed (old rotations inside a
    /// bundle are normal) – or it is signed by a key in force while only the root may rotate (the link
    /// older devices of the same bundle need). Errors: not signed by the set in force or the root,
    /// malformed, chain full.
    pub fn accept(&mut self, signed: &[u8]) -> Result<bool, UpdateError> {
        let envelope = sign::open_exact(&KEYS_MAGIC, signed, MAX_ROTATION)?;
        let rotation = Rotation::parse(envelope.body)?;
        if rotation.set.serial <= self.current.serial {
            return Ok(false);
        }
        let by_root = check(&envelope, &self.roots, &self.current)?;
        if self.root_only && !by_root {
            return Ok(false);
        }
        let to = if by_root || !self.root_chain.links.is_empty() {
            &mut self.root_chain
        } else {
            &mut self.chain
        };
        to.push(signed, rotation.set.serial, self.burned_serial)?;
        self.current = rotation.set;
        Ok(true)
    }
}

/// Whether the offline root signed the link; else a key of `set` must have. The key identifier says which,
/// the domain keeps the two apart (a key that is both never signs one as the other).
fn check(link: &Envelope<'_>, roots: &[PublicKey], set: &KeySet) -> Result<bool, UpdateError> {
    if roots.iter().any(|root| key_id(root) == link.key_id)
        && link.verify(KEYS_ROOT_DOMAIN, roots).is_ok()
    {
        return Ok(true);
    }
    link.verify(KEYS_DOMAIN, &set.keys).map(|()| false)
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
