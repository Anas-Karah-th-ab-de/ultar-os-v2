//! Revoked package keys (`revoked.list`, server/ultar-signd/SIGNING.md §5).
//!
//! A key on the list no longer counts, even if a key file still names it: a package it signed
//! is refused at installation ([`crate::install_at`], the launcher) and an installed app it
//! signed no longer starts (the launcher). Two sources make up the list in force:
//!
//! 1. **The image's list** `/etc/ultar/trusted-keys/revoked.list` ([`BASE_FILE`]): lines
//!    `revoke <hex public key>` (`#` comments and empty lines allowed), shipped with the
//!    verified system image and therefore trusted as it is. No file: nothing revoked by it.
//!    A file that cannot be read or holds a line that is neither: fail closed ([`DAMAGED`]).
//! 2. **The signed list** (a revocation without waiting for a system update): the document
//!
//!    ```text
//!    ultar-revoked 1
//!    serial=<number, 1 or more>
//!    revoke <hex public key>        (sorted, each once, at most MAX_ENTRIES)
//!    ```
//!
//!    signed with a key of the **system-app** directory (`trusted-keys/system`, the key
//!    `ultar-signd` holds as `system`) over `"ultar-revoked-v1\n" + hex(sha256(body)) + "\n"`,
//!    blob `"<key-id>\n<base64 signature>"` as for packages and the catalogue. The store server
//!    serves it as `ultar-revoked.list` + `.sig` ([`CANDIDATE_FILE`]); the Store app copies both
//!    into its publish directory, and the launcher takes them over ([`adopt`]) into its own
//!    state (`/data/ultar/launcher/revoked.list`, [`STORED_FILE`]: blob and body in one file,
//!    written atomically).
//!
//! Taking a signed list over is all or nothing, and the list only grows:
//!
//! * its signature must verify against a system key that is not revoked itself (by the image's
//!   list, the list in force or the new list);
//! * its serial must be **larger** than the serial of the list in force (an older list – a
//!   replay – is refused; the same list again changes nothing);
//! * it must still revoke every key the list in force revokes (a list never takes a
//!   revocation back; a key is replaced by rotation, not un-revoked).
//!
//! Anything else is refused and the list in force stays. Without any signed list the device
//! uses the built-in empty list with serial 0. A stored list that does not verify any more
//! (damaged on the disk) fails closed: [`load`] answers [`DAMAGED`] and nothing is installed
//! or started until a valid list replaces it ([`adopt`] accepts any valid list then – only
//! who can write the launcher's state can bring that about).

use crate::{key_fingerprint, sha256_hex, trusted_keys_named};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

/// Prefix of the signed message; keeps list signatures out of the package and catalogue domains.
pub const LIST_MAGIC: &str = "ultar-revoked-v1";
/// First line of a signed list.
pub const LIST_HEADER: &str = "ultar-revoked 1";
/// The image's list, in the store-keys directory (`/etc/ultar/trusted-keys/revoked.list`).
pub const BASE_FILE: &str = "revoked.list";
/// Where the list in force is kept, below the root (the launcher's state directory).
pub const STORED_FILE: &str = "data/ultar/launcher/revoked.list";
/// Name of a signed list as served and published (its signature: the same name + `.sig`).
pub const CANDIDATE_FILE: &str = "ultar-revoked.list";
/// Ending of the signature file of a published list.
pub const SIG_SUFFIX: &str = ".sig";
/// Most keys on a signed list.
pub const MAX_ENTRIES: usize = 1024;
/// Largest list file read (image list, signed list, stored list).
pub const MAX_LIST_BYTES: u64 = 128 * 1024;
/// Largest signature blob read.
const MAX_SIG_BYTES: u64 = 4096;

/// Refusal (a stable key, as the `pkg.stream.*` errors): the package was signed by a revoked key.
pub const REVOKED: &str = "pkg.revoke.revoked";
/// Refusal: the list in force cannot be read or does not verify (fail closed).
pub const DAMAGED: &str = "pkg.revoke.damaged";

/// The keys revoked on this device, and the serial of the signed list among them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revocations {
    serial: u64,
    keys: BTreeSet<[u8; 32]>,
}

impl Revocations {
    /// Nothing revoked (the built-in list, serial 0).
    pub fn none() -> Self {
        Self::default()
    }

    /// Serial of the signed list in force (0: none).
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Number of revoked keys.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Whether no key is revoked.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Whether `key` is revoked.
    pub fn revokes(&self, key: &VerifyingKey) -> bool {
        self.keys.contains(key.as_bytes())
    }

    /// Whether the signer recorded as `fingerprint` is revoked: the full identity
    /// ([`key_fingerprint`], 64 hex digits) or – an older record – its 16-digit short id.
    pub fn revokes_fingerprint(&self, fingerprint: &str) -> bool {
        let fingerprint = fingerprint.to_ascii_lowercase();
        if !matches!(fingerprint.len(), 16 | 64) {
            return false;
        }
        self.keys.iter().any(|key| {
            VerifyingKey::from_bytes(key)
                .map(|k| key_fingerprint(&k).starts_with(&fingerprint))
                .unwrap_or(false)
        })
    }

    /// Adds the keys of `other`; the serial stays.
    pub fn extend(&mut self, other: &Revocations) {
        self.keys.extend(other.keys.iter().copied());
    }

    fn add(&mut self, key: [u8; 32]) {
        self.keys.insert(key);
    }
}

/// A signed revocation list: the complete set of keys revoked by it, and its serial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevocationList {
    /// Serial; a larger one replaces a smaller one, never the other way round.
    pub serial: u64,
    /// Revoked public keys, sorted, each once.
    pub keys: Vec<[u8; 32]>,
}

impl RevocationList {
    /// The canonical body. Fails (`None`) for serial 0, too many keys, unsorted or doubled keys.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let sorted = self.keys.windows(2).all(|w| w[0] < w[1]);
        if self.serial == 0 || self.keys.len() > MAX_ENTRIES || !sorted {
            return None;
        }
        let mut out = format!("{LIST_HEADER}\nserial={}\n", self.serial);
        for key in &self.keys {
            let _ = writeln!(out, "revoke {}", hex::encode(key));
        }
        Some(out.into_bytes())
    }

    /// Parses a body; only the canonical form is accepted (parse, encode again, compare).
    pub fn parse(body: &[u8]) -> Option<Self> {
        if body.len() as u64 > MAX_LIST_BYTES {
            return None;
        }
        let text = std::str::from_utf8(body).ok()?;
        let mut lines = text.lines();
        if lines.next() != Some(LIST_HEADER) {
            return None;
        }
        let serial = lines.next()?.strip_prefix("serial=")?.parse().ok()?;
        let keys = lines
            .map(|line| revoke_line(line).flatten())
            .collect::<Option<Vec<_>>>()?;
        let list = Self { serial, keys };
        (list.encode()?.as_slice() == body).then_some(list)
    }

    /// The keys as a set, with this list's serial.
    pub fn revocations(&self) -> Revocations {
        Revocations {
            serial: self.serial,
            keys: self.keys.iter().copied().collect(),
        }
    }
}

/// `Some(Some(key))` for `revoke <hex key>`, `Some(None)` for a line that is no revocation,
/// `None` for a `revoke` line whose key is not a valid public key.
fn revoke_line(line: &str) -> Option<Option<[u8; 32]>> {
    let Some(hex_key) = line.strip_prefix("revoke ") else {
        return Some(None);
    };
    let mut key = [0u8; 32];
    hex::decode_to_slice(hex_key.trim(), &mut key).ok()?;
    VerifyingKey::from_bytes(&key).ok()?;
    Some(Some(key))
}

/// The keys of the `revoke <hex key>` lines in `text` (lines of a trusted-keys directory, as
/// `ultar-catalog` reads them; a line whose key is not valid revokes nothing).
pub(crate) fn in_dir(text: &str) -> Revocations {
    let mut out = Revocations::none();
    for key in text.lines().filter_map(|l| revoke_line(l.trim()).flatten()) {
        out.add(key);
    }
    out
}

/// The message signed over a list body.
pub fn list_message(body: &[u8]) -> Vec<u8> {
    format!("{LIST_MAGIC}\n{}\n", sha256_hex(body)).into_bytes()
}

/// Signs a list body; answers the blob `"<key-id>\n<base64 signature>"` (publisher tools,
/// tests – on the server `ultar-signd sign-revoked` does it with the system key).
pub fn sign_list(body: &[u8], signing: &SigningKey) -> String {
    let sig = signing.sign(&list_message(body));
    format!(
        "{}\n{}",
        crate::key_id(&signing.verifying_key()),
        B64.encode(sig.to_bytes())
    )
}

/// The canonical body of a list with `serial` revoking the keys `hex_keys` (hex public keys,
/// any order, doubles dropped); `None` for an invalid key, serial 0 or too many keys.
pub fn list_body(serial: u64, hex_keys: &[&str]) -> Option<Vec<u8>> {
    let mut keys = BTreeSet::new();
    for text in hex_keys {
        keys.insert(revoke_line(&format!("revoke {text}"))??);
    }
    RevocationList {
        serial,
        keys: keys.into_iter().collect(),
    }
    .encode()
}

/// [`sign_list`] with a private key in hex (as `upkg-keygen` writes it).
pub fn sign_list_hex(body: &[u8], hex_private: &str) -> Result<String, String> {
    crate::load_signing(hex_private).map(|key| sign_list(body, &key))
}

/// The `revoke` lines of the image's list (`None`: unreadable or a line that is neither a
/// revocation, a comment nor empty). No file: nothing revoked.
fn base(file: &Path) -> Option<Revocations> {
    let text = match read_bounded(file, MAX_LIST_BYTES) {
        Ok(Some(bytes)) => String::from_utf8(bytes).ok()?,
        Ok(None) => return Some(Revocations::none()),
        Err(()) => return None,
    };
    let mut out = Revocations::none();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.add(revoke_line(line)??);
    }
    Some(out)
}

/// The file's bytes; `Ok(None)` if it does not exist, `Err` if it cannot be read, is no
/// regular file or is larger than `max`.
fn read_bounded(file: &Path, max: u64) -> Result<Option<Vec<u8>>, ()> {
    let meta = match std::fs::symlink_metadata(file) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    if !meta.is_file() || meta.len() > max {
        return Err(());
    }
    std::fs::read(file).map(Some).map_err(|_| ())
}

/// Verifies `blob` over `body` against the keys of `signers_dir` that `revoked` does not
/// name, and parses the list.
pub fn verify_list(
    body: &[u8],
    blob: &str,
    signers_dir: &Path,
    revoked: &Revocations,
) -> Result<RevocationList, String> {
    let list = RevocationList::parse(body).ok_or("pkg.revoke.invalid")?;
    let sig_b64 = blob.lines().nth(1).unwrap_or("").trim();
    let bytes = B64
        .decode(sig_b64)
        .map_err(|_| "pkg.revoke.signature".to_string())?;
    let arr: [u8; 64] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "pkg.revoke.signature".to_string())?;
    let sig = Signature::from_bytes(&arr);
    let mut revoked = revoked.clone();
    revoked.extend(&list.revocations());
    let (keys, in_dir) = trusted_keys_named(signers_dir);
    revoked.extend(&in_dir);
    let message = list_message(body);
    let signed = keys
        .iter()
        .any(|(_, k)| !revoked.revokes(k) && k.verify_strict(&message, &sig).is_ok());
    if signed {
        Ok(list)
    } else {
        Err("pkg.revoke.signer".into())
    }
}

/// The list in force kept in `stored`: `Ok(None)` without one, `Err` if it does not verify.
fn stored_list(
    stored: &Path,
    signers_dir: &Path,
    base: &Revocations,
) -> Result<Option<RevocationList>, ()> {
    let Some(bytes) = read_bounded(stored, MAX_LIST_BYTES + MAX_SIG_BYTES)? else {
        return Ok(None);
    };
    let (blob, body) = split_stored(&bytes).ok_or(())?;
    verify_list(body, blob, signers_dir, base)
        .map(Some)
        .map_err(|_| ())
}

/// A stored file: the signature blob's two lines, then the body.
fn split_stored(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let first = bytes.iter().position(|b| *b == b'\n')?;
    let second = first + 1 + bytes[first + 1..].iter().position(|b| *b == b'\n')?;
    let blob = std::str::from_utf8(&bytes[..second]).ok()?;
    Some((blob, &bytes[second + 1..]))
}

/// The keys revoked on this device: the image's list `base_file` and the signed list kept in
/// `stored` (verified again against `signers_dir`). Fails closed ([`DAMAGED`]) when either
/// cannot be read or the stored one does not verify. Neither there: nothing revoked, serial 0.
pub fn load(base_file: &Path, stored: &Path, signers_dir: &Path) -> Result<Revocations, String> {
    let mut all = base(base_file).ok_or(DAMAGED)?;
    if let Some(list) = stored_list(stored, signers_dir, &all).map_err(|()| DAMAGED)? {
        all.serial = list.serial;
        all.extend(&list.revocations());
    }
    Ok(all)
}

/// [`load`] for the device below `root` whose store keys lie in `trusted_dir`: the image's
/// list `trusted_dir/revoked.list`, the list in force `root/`[`STORED_FILE`], signed by a key
/// of `trusted_dir/system`.
pub fn on_device(trusted_dir: &Path, root: &Path) -> Result<Revocations, String> {
    load(
        &trusted_dir.join(BASE_FILE),
        &root.join(STORED_FILE),
        &trusted_dir.join("system"),
    )
}

/// What [`adopt`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adopted {
    /// The list was newer and is now in force (its serial).
    Newer(u64),
    /// It is the list already in force.
    Unchanged,
}

/// Takes the signed list `body` with signature `blob` over as the list in force (`stored`) –
/// only if it verifies, is newer than the list in force and keeps all its revocations (module
/// documentation). On every refusal the list in force stays as it is.
pub fn adopt(
    body: &[u8],
    blob: &str,
    base_file: &Path,
    stored: &Path,
    signers_dir: &Path,
) -> Result<Adopted, String> {
    let base = base(base_file).ok_or(DAMAGED)?;
    // a damaged list in force is replaced by any valid one (see the module documentation)
    let current = stored_list(stored, signers_dir, &base).ok().flatten();
    let mut revoked = base;
    if let Some(current) = &current {
        revoked.extend(&current.revocations());
    }
    let list = verify_list(body, blob, signers_dir, &revoked)?;
    if let Some(current) = &current {
        if list.serial < current.serial {
            return Err("pkg.revoke.older".into());
        }
        if list.serial == current.serial {
            return if list == *current {
                Ok(Adopted::Unchanged)
            } else {
                Err("pkg.revoke.same_serial".into())
            };
        }
        if !current.keys.iter().all(|k| list.keys.contains(k)) {
            return Err("pkg.revoke.takes_back".into());
        }
    }
    let mut file = blob.trim_end().as_bytes().to_vec();
    file.push(b'\n');
    file.extend_from_slice(body);
    write_atomic(stored, &file).map_err(|e| format!("pkg.revoke.store ({e})"))?;
    Ok(Adopted::Newer(list.serial))
}

/// [`adopt`] for a list published in `dir` ([`CANDIDATE_FILE`] and its `.sig`); `Ok(None)`
/// when none is there.
pub fn adopt_from_dir(
    dir: &Path,
    base_file: &Path,
    stored: &Path,
    signers_dir: &Path,
) -> Result<Option<Adopted>, String> {
    let body = dir.join(CANDIDATE_FILE);
    let sig = dir.join(format!("{CANDIDATE_FILE}{SIG_SUFFIX}"));
    let unreadable = || "pkg.revoke.unreadable".to_string();
    let Some(body) = read_bounded(&body, MAX_LIST_BYTES).map_err(|()| unreadable())? else {
        return Ok(None);
    };
    let Some(blob) = read_bounded(&sig, MAX_SIG_BYTES).map_err(|()| unreadable())? else {
        return Ok(None);
    };
    let blob = String::from_utf8(blob).map_err(|_| unreadable())?;
    adopt(&body, &blob, base_file, stored, signers_dir).map(Some)
}

/// Writes `content` to `path` through a file beside it, synced, then renamed (`0644`).
fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    let tmp = path.with_file_name(format!(".{}.tmp", name.to_string_lossy()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&tmp)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)?;
    if let Some(parent) = path.parent() {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}
