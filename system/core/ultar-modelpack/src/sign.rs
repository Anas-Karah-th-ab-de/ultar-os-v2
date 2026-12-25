//! Signatures of model pack manifests: Ed25519 (strict) over a domain-separated digest,
//! checked against the device's trusted keys (`/etc/ultar/trusted-keys`, the same files,
//! ownership rules and revocation lines as catalogues and `.uap` packages). The prefix keeps a
//! catalogue or package signature from ever passing as a model pack signature.
//!
//! ```text
//! message = "ultar-modelpack-v1\n" + hex(sha256(body)) + "\n"
//! file <id>.modelpack.toml.sig = "<key-id>\n" + base64(64-byte signature)
//! ```

use crate::manifest::{Manifest, FORMAT};
use crate::Error;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ed25519_dalek::Signature;
use sha2::{Digest, Sha256};
use std::path::Path;
use ultar_catalog::sign::{key_id, trusted_keys};

/// The canonical message signed over a manifest body.
pub fn message(body: &[u8]) -> Vec<u8> {
    format!("{FORMAT}\n{}\n", hex::encode(Sha256::digest(body))).into_bytes()
}

/// Signs a manifest body (publisher tool and tests; the device never holds a private key).
pub fn sign(body: &[u8], key: &ed25519_dalek::SigningKey) -> String {
    use ed25519_dalek::Signer;
    let sig = key.sign(&message(body));
    format!(
        "{}\n{}",
        key_id(&key.verifying_key()),
        B64.encode(sig.to_bytes())
    )
}

/// Verifies `blob` over `body` against the trusted keys and answers the id of the key that
/// verified it (never the id the blob merely claims).
pub fn verify(body: &[u8], blob: &str, trusted: &Path) -> Result<String, Error> {
    let b64 = blob.lines().nth(1).unwrap_or("").trim();
    let bytes = B64.decode(b64).map_err(|_| Error::BadSignature)?;
    let arr = <[u8; 64]>::try_from(bytes.as_slice()).map_err(|_| Error::BadSignature)?;
    let sig = Signature::from_bytes(&arr);
    let msg = message(body);
    trusted_keys(trusted)
        .iter()
        .find(|k| k.verify_strict(&msg, &sig).is_ok())
        .map(key_id)
        .ok_or(Error::UnknownSigner)
}

/// Reads `<dir>/<file>` and its `.sig` once (capped), verifies, then parses the very bytes
/// that were verified.
pub fn load(path: &Path, trusted: &Path) -> Result<(Manifest, String), Error> {
    use std::io::Read;
    let mut body = Vec::new();
    std::fs::File::open(path)?
        .take(crate::manifest::MAX_MANIFEST + 1)
        .read_to_end(&mut body)?;
    if body.len() as u64 > crate::manifest::MAX_MANIFEST {
        return Err(Error::BadManifest("manifest too long".into()));
    }
    let mut sig_path = path.as_os_str().to_owned();
    sig_path.push(".sig");
    let mut blob = Vec::new();
    std::fs::File::open(Path::new(&sig_path))
        .map_err(|_| Error::BadSignature)?
        .take(4096)
        .read_to_end(&mut blob)
        .map_err(|_| Error::BadSignature)?;
    check(&body, &blob, trusted)
}

/// The manifest of `body` when `blob` is a signature of a trusted key over exactly these bytes,
/// and that key's id. Nothing of the body is read before the signature holds.
pub fn check(body: &[u8], blob: &[u8], trusted: &Path) -> Result<(Manifest, String), Error> {
    let blob = std::str::from_utf8(blob).map_err(|_| Error::BadSignature)?;
    let signer = verify(body, blob, trusted)?;
    let text = std::str::from_utf8(body).map_err(|_| Error::BadManifest("not UTF-8".into()))?;
    Ok((Manifest::parse(text)?, signer))
}
