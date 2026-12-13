//! External signer: the release tools sign without ever holding the private key.
//!
//! A key argument `ext:<name>` (instead of a key file) names a key in a key service. The tools
//! build the exact bytes to be signed themselves (domain-separated layouts, at most
//! [`MAX_MESSAGE`] bytes) and hand only those to the program in the environment variable
//! [`PROGRAM_ENV`]:
//!
//! | Call | stdin | stdout |
//! |---|---|---|
//! | `$ULTAR_SIGNER public <name>` | – | hex of the key's DER `SubjectPublicKeyInfo` |
//! | `$ULTAR_SIGNER sign <name>` | the message (1..=4096 bytes) | the raw Ed25519 signature (64 bytes) |
//! | `$ULTAR_SIGNER sign-digest <name>` | a SHA-256 digest (32 bytes) | the raw RSA PKCS#1 v1.5 signature |
//!
//! In the GitHub delivery the program is `tools/release/kms-signer.sh` (AWS KMS, keys in HSMs,
//! the job gets the right to sign through OIDC); in tests `tools/release/test-signer.sh`
//! (throw-away keys with openssl). Nothing the program answers is trusted: every Ed25519
//! signature is checked with `verify_strict` against the public key asked before; an RSA
//! signature is checked by the caller (`ultar-sb-sign`) against the certificate.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use std::fmt;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Environment variable with the signer program.
pub const PROGRAM_ENV: &str = "ULTAR_SIGNER";
/// Prefix of a key argument that names a key of the signer program.
pub const PREFIX: &str = "ext:";
/// Longest message handed to the signer (AWS KMS signs at most 4096 bytes raw).
pub const MAX_MESSAGE: usize = 4096;
/// Largest answer read from the signer program.
const MAX_ANSWER: u64 = 16 * 1024;
/// DER prefix of an Ed25519 `SubjectPublicKeyInfo` (RFC 8410): the key follows.
pub const ED25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

/// Why the external signer did not sign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignerError {
    /// `ULTAR_SIGNER` is not set.
    NoProgram,
    /// The key name is not 1..=40 of `a-z 0-9 -`.
    BadName(String),
    /// The message is empty or longer than [`MAX_MESSAGE`].
    BadLength(usize),
    /// The program could not be started or read.
    Run(String),
    /// The program ended with an error (its stderr, shortened).
    Failed(String),
    /// The answer is not what the protocol says.
    Answer(String),
    /// The signature does not verify with the key's public key.
    Mismatch(String),
}

impl fmt::Display for SignerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProgram => write!(
                f,
                "{PROGRAM_ENV} is not set (the signer program for ext: keys)"
            ),
            Self::BadName(n) => write!(f, "bad key name {n:?} (1-40 of a-z 0-9 -)"),
            Self::BadLength(n) => write!(f, "message of {n} bytes (1..={MAX_MESSAGE})"),
            Self::Run(e) => write!(f, "signer program: {e}"),
            Self::Failed(e) => write!(f, "signer program failed: {e}"),
            Self::Answer(e) => write!(f, "signer program answered nonsense: {e}"),
            Self::Mismatch(n) => write!(
                f,
                "signature of key {n} does not verify with its public key"
            ),
        }
    }
}

impl std::error::Error for SignerError {}

/// The key name of `ext:<name>`, `None` for anything else (a key file).
pub fn external_name(spec: &str) -> Option<&str> {
    spec.strip_prefix(PREFIX)
}

fn check_name(name: &str) -> Result<(), SignerError> {
    let ok = (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-');
    if ok {
        Ok(())
    } else {
        Err(SignerError::BadName(name.to_string()))
    }
}

fn program() -> Result<PathBuf, SignerError> {
    match std::env::var_os(PROGRAM_ENV) {
        Some(p) if !p.is_empty() => Ok(PathBuf::from(p)),
        _ => Err(SignerError::NoProgram),
    }
}

/// Runs `$ULTAR_SIGNER <args…>` with `input` on stdin; answers its stdout.
pub fn run(args: &[&str], input: &[u8]) -> Result<Vec<u8>, SignerError> {
    let program = program()?;
    let mut child = Command::new(&program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| SignerError::Run(format!("{}: {e}", program.display())))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| SignerError::Run("no stdin".into()))?;
    let data = input.to_vec();
    // write in a thread: a program that answers before reading everything must not block us
    let writer = std::thread::spawn(move || stdin.write_all(&data));
    let mut out = Vec::new();
    child
        .stdout
        .take()
        .ok_or_else(|| SignerError::Run("no stdout".into()))?
        .take(MAX_ANSWER + 1)
        .read_to_end(&mut out)
        .map_err(|e| SignerError::Run(e.to_string()))?;
    let mut err = Vec::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.by_ref().take(4096).read_to_end(&mut err);
    }
    let status = child.wait().map_err(|e| SignerError::Run(e.to_string()))?;
    let written = writer
        .join()
        .map_err(|_| SignerError::Run("stdin writer".into()))?;
    if !status.success() {
        let text = String::from_utf8_lossy(&err);
        let text = text.trim();
        return Err(SignerError::Failed(if text.is_empty() {
            format!("{status}")
        } else {
            text.chars().take(400).collect()
        }));
    }
    written.map_err(|e| SignerError::Run(format!("stdin: {e}")))?;
    if out.len() as u64 > MAX_ANSWER {
        return Err(SignerError::Answer("too long".into()));
    }
    Ok(out)
}

/// Decodes lowercase or uppercase hex, ignoring surrounding white space.
pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim();
    if !t.len().is_multiple_of(2) {
        return None;
    }
    (0..t.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(t.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Lowercase hex.
pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The DER `SubjectPublicKeyInfo` of key `name` as the signer program reports it.
pub fn public_spki(name: &str) -> Result<Vec<u8>, SignerError> {
    check_name(name)?;
    let out = run(&["public", name], b"")?;
    let text =
        std::str::from_utf8(&out).map_err(|_| SignerError::Answer("public: not text".into()))?;
    let der = hex_decode(text).ok_or_else(|| SignerError::Answer("public: not hex".into()))?;
    if der.first() != Some(&0x30) || der.len() < 32 {
        return Err(SignerError::Answer(
            "public: not a DER SubjectPublicKeyInfo".into(),
        ));
    }
    Ok(der)
}

/// An Ed25519 key of the signer program.
#[derive(Debug, Clone)]
pub struct External {
    name: String,
    public: VerifyingKey,
}

impl External {
    /// Asks the program for the public key of `name` (an Ed25519 key, else an error).
    pub fn open(name: &str) -> Result<Self, SignerError> {
        let der = public_spki(name)?;
        let key = der
            .strip_prefix(&ED25519_SPKI_PREFIX[..])
            .and_then(|k| <[u8; 32]>::try_from(k).ok())
            .ok_or_else(|| SignerError::Answer(format!("key {name} is not an Ed25519 key")))?;
        let public = VerifyingKey::from_bytes(&key)
            .map_err(|_| SignerError::Answer(format!("key {name}: not a valid Ed25519 point")))?;
        Ok(Self {
            name: name.to_string(),
            public,
        })
    }

    /// The key name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The public key.
    pub fn public(&self) -> [u8; 32] {
        self.public.to_bytes()
    }

    /// Signs `message`; the answer is checked with `verify_strict` before it is returned.
    pub fn sign(&self, message: &[u8]) -> Result<[u8; 64], SignerError> {
        if message.is_empty() || message.len() > MAX_MESSAGE {
            return Err(SignerError::BadLength(message.len()));
        }
        let out = run(&["sign", &self.name], message)?;
        let bytes: [u8; 64] = out
            .as_slice()
            .try_into()
            .map_err(|_| SignerError::Answer(format!("sign: {} bytes, not 64", out.len())))?;
        let signature = Signature::from_bytes(&bytes);
        self.public
            .verify_strict(message, &signature)
            .map_err(|_| SignerError::Mismatch(self.name.clone()))?;
        Ok(bytes)
    }
}

/// An Ed25519 signing key: a secret from a key file (development, laboratory, the release server
/// of old) or a key of the signer program (`ext:<name>`).
#[derive(Debug, Clone)]
pub enum Ed25519Key {
    /// The secret itself.
    Secret(SigningKey),
    /// A key the signer program holds.
    External(External),
}

impl Ed25519Key {
    /// `ext:<name>` → the signer program's key; anything else is a key file read by `read_secret`.
    pub fn open<E: fmt::Display>(
        spec: &str,
        read_secret: impl FnOnce(&str) -> Result<[u8; 32], E>,
    ) -> Result<Self, String> {
        match external_name(spec) {
            Some(name) => External::open(name)
                .map(Self::External)
                .map_err(|e| e.to_string()),
            None => read_secret(spec)
                .map(|s| Self::Secret(SigningKey::from_bytes(&s)))
                .map_err(|e| e.to_string()),
        }
    }

    /// The key of a secret.
    pub fn from_secret(secret: &[u8; 32]) -> Self {
        Self::Secret(SigningKey::from_bytes(secret))
    }

    /// The public key.
    pub fn public(&self) -> [u8; 32] {
        match self {
            Self::Secret(k) => k.verifying_key().to_bytes(),
            Self::External(e) => e.public(),
        }
    }

    /// Signs `message`.
    pub fn sign(&self, message: &[u8]) -> Result<[u8; 64], SignerError> {
        match self {
            Self::Secret(k) => Ok(k.sign(message).to_bytes()),
            Self::External(e) => e.sign(message),
        }
    }

    /// True for a key of the signer program.
    pub fn is_external(&self) -> bool {
        matches!(self, Self::External(_))
    }
}

/// Raw RSA PKCS#1 v1.5 signature of a SHA-256 `digest` by key `name` – NOT checked here; the
/// caller checks it against the certificate it embeds (`ultar-sb-sign`).
pub fn sign_digest_unchecked(name: &str, digest: &[u8; 32]) -> Result<Vec<u8>, SignerError> {
    check_name(name)?;
    let out = run(&["sign-digest", name], digest)?;
    if !(128..=1024).contains(&out.len()) {
        return Err(SignerError::Answer(format!(
            "sign-digest: {} bytes is no RSA signature",
            out.len()
        )));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names() {
        assert_eq!(external_name("ext:store"), Some("store"));
        assert_eq!(external_name("/var/lib/x.secret"), None);
        for good in ["store", "sb-db", "boot-kernel", "a1"] {
            assert!(check_name(good).is_ok(), "{good}");
        }
        for bad in ["", "-x", "Store", "a/b", "a b", "a.b", &"x".repeat(41)] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(hex_decode(" 00ff10\n"), Some(vec![0, 255, 16]));
        assert_eq!(hex_decode("0"), None);
        assert_eq!(hex_decode("zz"), None);
        assert_eq!(hex_encode(&[1, 0xab]), "01ab");
    }

    #[test]
    fn secret_keys_sign_like_dalek() {
        let k = Ed25519Key::from_secret(&[7; 32]);
        let sig = k.sign(b"m").unwrap_or([0; 64]);
        let public = VerifyingKey::from_bytes(&k.public()).ok();
        assert!(public
            .map(|p| p.verify_strict(b"m", &Signature::from_bytes(&sig)).is_ok())
            .unwrap_or(false));
        assert!(!k.is_external());
    }
}
