//! The installation secret at rest: encrypted under a key that only this machine's TPM holds
//! (`/proc/ultar/ident_key`; `docs/DEVICE-IDENTITY.md` §12 "At rest").
//!
//! Every TPM has files of its own in the state folder, named after it: `secret.<tpm>.tpm` and
//! `anchors.<tpm>`. A disk copied into another machine gets an identity of its own there; back in
//! the first machine it has the first one again. A machine without a TPM keeps the plain file.

use crate::secret::{Secret, SECRET_BYTES};
use crate::{ANCHORS_FILE, SECRET_FILE};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// First line of a sealed file; signed along (associated data).
const HEAD: &[u8] = b"ultar-ident-sealed-v1\n";
const NONCE_BYTES: usize = 24;

/// The key of this machine's TPM.
pub struct TpmKey(Secret);

/// Where the secret of a start came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// No TPM: the plain file, private to root.
    Plain,
    /// Sealed at an earlier start.
    Sealed,
    /// Sealed at this start for the first time.
    New,
    /// This folder belongs to another TPM (copied disk, new mainboard, cleared TPM): this machine
    /// got an identity of its own, the other one stays as it was.
    Moved,
}

/// The identity of one start.
pub struct Identity {
    /// The secret every id is derived from.
    pub secret: Secret,
    /// Where it came from.
    pub origin: Origin,
    /// The anchors that belong to it.
    pub anchors: PathBuf,
}

fn refused(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, text)
}

impl TpmKey {
    /// The kernel's text (64 hexadecimal digits); `None`: this machine has no TPM key.
    pub fn parse(text: &str) -> Option<Self> {
        crate::anchors::unhex(text.trim()).map(|key| Self(Secret::from_bytes(key)))
    }

    /// 32 bytes of this machine for the purpose `label`.
    pub(crate) fn derive(&self, label: &str) -> [u8; 32] {
        self.0.derive(label, b"")
    }

    /// Names the TPM in file names; says nothing about the key.
    fn name(&self) -> String {
        crate::anchors::hex(&self.derive("ultar-ident-tpm-v1")[..8])
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        let key = Key::from(self.derive("ultar-ident-seal-v1"));
        XChaCha20Poly1305::new(&key)
    }

    /// `secret` encrypted under this TPM's key.
    pub fn seal(&self, secret: &Secret) -> io::Result<Vec<u8>> {
        let mut nonce = [0u8; NONCE_BYTES];
        getrandom::getrandom(&mut nonce).map_err(io::Error::other)?;
        let payload = Payload {
            msg: secret.bytes(),
            aad: HEAD,
        };
        let sealed = self
            .cipher()
            .encrypt(XNonce::from_slice(&nonce), payload)
            .map_err(|_| io::Error::other("secret: not encrypted"))?;
        Ok([HEAD, &nonce, &sealed].concat())
    }

    /// The secret in `sealed`; `None`: damaged, or of another TPM.
    pub fn open(&self, sealed: &[u8]) -> Option<Secret> {
        let rest = sealed.strip_prefix(HEAD)?;
        let (nonce, msg) = rest.split_at_checked(NONCE_BYTES)?;
        let mut plain = self
            .cipher()
            .decrypt(XNonce::from_slice(nonce), Payload { msg, aad: HEAD })
            .ok()?;
        let secret = <[u8; SECRET_BYTES]>::try_from(plain.as_slice()).ok();
        plain.fill(0);
        secret.map(Secret::from_bytes)
    }
}

/// The identity of this machine in `state`, made at the first start. With a TPM key the secret lies
/// there only encrypted; a plain file of an earlier version is taken over at the first start and
/// removed at the next one, when the sealed one has proved itself (until then an older system in
/// the other slot still finds it).
pub fn obtain(state: &Path, key: Option<&TpmKey>) -> io::Result<Identity> {
    let plain = state.join(SECRET_FILE);
    let Some(key) = key else {
        if foreign_seals(state, None)? {
            return Err(refused(
                "secret: sealed for a TPM that does not answer at this start",
            ));
        }
        let secret = Secret::load_or_create(&plain)?;
        close(state, &plain)?;
        return Ok(Identity {
            secret,
            origin: Origin::Plain,
            anchors: state.join(ANCHORS_FILE),
        });
    };
    let name = key.name();
    let sealed = state.join(format!("{SECRET_FILE}.{name}.tpm"));
    let anchors = state.join(format!("{ANCHORS_FILE}.{name}"));
    let (secret, origin) = match fs::read(&sealed) {
        Ok(bytes) => {
            let secret = key.open(&bytes).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "secret: sealed file damaged")
            })?;
            remove_plain(state)?;
            (secret, Origin::Sealed)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => first_seal(state, key, &sealed, &anchors)?,
        Err(e) => return Err(e),
    };
    Ok(Identity {
        secret,
        origin,
        anchors,
    })
}

/// The first start with this TPM: takes the plain secret over, or makes a new one.
fn first_seal(
    state: &Path,
    key: &TpmKey,
    sealed: &Path,
    anchors: &Path,
) -> io::Result<(Secret, Origin)> {
    let moved = foreign_seals(state, Some(&key.name()))?;
    fs::create_dir_all(state)?;
    fs::set_permissions(state, fs::Permissions::from_mode(0o700))?;
    let old = match Secret::load(&state.join(SECRET_FILE)) {
        Ok(secret) => Some(secret),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    // the plain file beside somebody else's seal belongs to that machine
    let old = old.filter(|_| !moved);
    let taken_over = old.is_some();
    let secret = match old {
        Some(secret) => secret,
        None => Secret::generate()?,
    };
    write_private(sealed, &key.seal(&secret)?)?;
    // read back from the disk before anything relies on it
    let again = key.open(&fs::read(sealed)?);
    if again.map(|s| *s.bytes()) != Some(*secret.bytes()) {
        let _ = fs::remove_file(sealed);
        return Err(io::Error::other("secret: the sealed file does not open"));
    }
    if taken_over {
        if let Ok(text) = fs::read(state.join(ANCHORS_FILE)) {
            write_private(anchors, &text)?;
        }
    }
    Ok((secret, if moved { Origin::Moved } else { Origin::New }))
}

/// Whether the folder holds a secret sealed for another TPM than `own`.
fn foreign_seals(state: &Path, own: Option<&str>) -> io::Result<bool> {
    let entries = match fs::read_dir(state) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let name = entry?.file_name();
        let tpm = name
            .to_str()
            .and_then(|n| n.strip_prefix(SECRET_FILE)?.strip_prefix('.'))
            .and_then(|n| n.strip_suffix(".tpm"));
        if tpm.is_some_and(|t| Some(t) != own) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The plain file and its anchors go, now that the sealed ones are used.
fn remove_plain(state: &Path) -> io::Result<()> {
    for file in [SECRET_FILE, ANCHORS_FILE] {
        match fs::remove_file(state.join(file)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Folder and plain file private to their owner (until 24.12.2026 the launcher's group read them
/// here; now it gets a copy per start, [`Secret::hand_out`]).
fn close(state: &Path, plain: &Path) -> io::Result<()> {
    for (path, mode) in [(state, 0o700), (plain, 0o600)] {
        if fs::metadata(path)?.permissions().mode() & 0o7777 != mode {
            fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

/// `bytes` at `path`, whole or not at all: `0600`, on the disk before it gets its name.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("new");
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    match path.parent() {
        Some(dir) => fs::File::open(dir)?.sync_all(),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "rest_tests.rs"]
mod tests;
