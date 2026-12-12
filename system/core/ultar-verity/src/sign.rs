//! The signed envelope of `verity.conf` – the format of `ultar_secure::signed` (made on the
//! release server by `uverity-sign` / `sign-verity.sh`):
//!
//! `"UVR1"` · u16 length (LE) · bytes of verity.conf · key id (8) · Ed25519 signature (64)
//!
//! signed: `"ultar-verity-v1\n"` + the bytes of verity.conf; key id: first 8 bytes of
//! SHA-256(public key). The trusted keys are built in: the release key (the file that already
//! carries the update key) and, in a laboratory build only, the open development key.

use alloc::vec::Vec;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// Magic of the envelope.
pub const MAGIC: [u8; 4] = *b"UVR1";
/// Domain of the signature.
pub const DOMAIN: &[u8] = b"ultar-verity-v1\n";
/// Longest `verity.conf`.
pub const MAX_CONF: usize = 4096;
/// Bytes around the configuration: magic, length, key id, signature.
pub const OVERHEAD: usize = 4 + 2 + 8 + 64;
/// Longest envelope.
pub const MAX_SIG: usize = MAX_CONF + OVERHEAD;

use crate::{LAB_KEYS, RELEASE_KEYS};

/// Why a signature is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignError {
    /// Not the form of the envelope.
    Malformed,
    /// No key is built in.
    NoTrustedKeys,
    /// Signed by a key this build does not trust.
    UnknownKey,
    /// The signature does not match.
    BadSignature,
    /// The signed bytes are not the `verity.conf` of the image.
    ConfChanged,
}

/// First 8 bytes of SHA-256(key).
pub fn key_id(key: &[u8; 32]) -> [u8; 8] {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(key);
    let mut id = [0u8; 8];
    id.copy_from_slice(&d[..8]);
    id
}

/// Keys, one per line as 64 hex digits; empty lines and `#` lines do not count. `None` when a line
/// is not a key.
pub fn parse_keys(text: &str) -> Option<Vec<[u8; 32]>> {
    let mut keys = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut k = [0u8; 32];
        if !crate::hex::decode_into(line, &mut k) {
            return None;
        }
        keys.push(k);
    }
    Some(keys)
}

/// The built-in keys; `lab` adds the development key.
pub fn trusted_keys(lab: bool) -> Vec<[u8; 32]> {
    let mut keys = parse_keys(RELEASE_KEYS).unwrap_or_default();
    if lab {
        keys.extend(parse_keys(LAB_KEYS).unwrap_or_default());
    }
    keys
}

fn message(conf: &[u8]) -> Vec<u8> {
    [DOMAIN, conf].concat()
}

/// The configuration bytes inside an envelope (no signature check).
pub fn body(sig: &[u8]) -> Option<&[u8]> {
    if sig.len() < OVERHEAD || sig[..4] != MAGIC {
        return None;
    }
    let len = usize::from(u16::from_le_bytes([sig[4], sig[5]]));
    (len > 0 && len <= MAX_CONF && sig.len() == len + OVERHEAD).then(|| &sig[6..6 + len])
}

/// Checks envelope `sig` against `conf` (the exact bytes in the image) and `keys`.
pub fn verify(conf: &[u8], sig: &[u8], keys: &[[u8; 32]]) -> Result<(), SignError> {
    let body = body(sig).ok_or(SignError::Malformed)?;
    let tail = &sig[6 + body.len()..];
    let (id, signature) = tail.split_at(8);
    let signature = Signature::from_slice(signature).map_err(|_| SignError::Malformed)?;
    if keys.is_empty() {
        return Err(SignError::NoTrustedKeys);
    }
    let key = keys
        .iter()
        .find(|k| key_id(k)[..] == *id)
        .ok_or(SignError::UnknownKey)?;
    let key = VerifyingKey::from_bytes(key).map_err(|_| SignError::UnknownKey)?;
    key.verify_strict(&message(body), &signature)
        .map_err(|_| SignError::BadSignature)?;
    if body != conf {
        return Err(SignError::ConfChanged);
    }
    Ok(())
}

/// The envelope for `conf` signed with `secret` (tests and laboratory; the release is signed by
/// `uverity-sign` on the release server).
pub fn seal(conf: &[u8], secret: &[u8; 32]) -> Option<Vec<u8>> {
    let key = SigningKey::from_bytes(secret);
    let signed: Result<_, core::convert::Infallible> =
        seal_with(conf, &key.verifying_key().to_bytes(), |m| {
            Ok(key.sign(m).to_bytes())
        });
    signed.ok().flatten()
}

/// [`seal`] with the signature made by `sign` for the key `public` (an external signer holds the
/// secret: `uverity-mk sign --key ext:<name>`). `Ok(None)` for an empty or too long `conf`.
pub fn seal_with<E>(
    conf: &[u8],
    public: &[u8; 32],
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>,
) -> Result<Option<Vec<u8>>, E> {
    let Some(len) = u16::try_from(conf.len())
        .ok()
        .filter(|l| *l > 0 && usize::from(*l) <= MAX_CONF)
    else {
        return Ok(None);
    };
    let s = sign(&message(conf))?;
    let mut out = Vec::with_capacity(conf.len() + OVERHEAD);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(conf);
    out.extend_from_slice(&key_id(public));
    out.extend_from_slice(&s);
    Ok(Some(out))
}

/// The public key of `secret`.
pub fn public_of(secret: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}
