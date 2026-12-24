//! The signature of a start image: the kernel of a slot (`ultar-kernel-a|b`) and the rescue image
//! (`\EFI\ULTAR\RESCUE.EFI`). The A/B loader checks it before it hands the image to the firmware
//! (`docs/archiv/integration/boot-ab.md`); an image without a valid signature is never started.
//!
//! The signature is a trailer of [`TRAILER_LEN`] bytes right behind the PE image (whose length the
//! PE headers give, [`crate::pe::image_len`]):
//!
//! ```text
//! 0   "UKS2"
//! 4   role (1 = slot kernel, 2 = rescue image), 3 zero bytes
//! 8   u64 LE  length of the PE image (the bytes the firmware gets)
//! 16  u64 LE  version (the release number, as rollback_index of verity.conf; the loader's floor)
//! 24  SHA-256 of the PE image
//! 56  certificate of the subkey (128 bytes, `UKC1`, [`crate::kerncert`]): a root allows the subkey
//!     roles and a version range
//! 184 Ed25519 signature of the subkey over DOMAIN ‖ bytes 0..184
//! 248 8 zero bytes (reserved)
//! ```
//!
//! Chain: a root key of the start chain (built in: `ultar-secure/keys/boot-root.ed25519`; in a
//! laboratory build also the open development key) signs the certificate, the subkey named in it
//! signs the trailer. A root may certify itself (`trailer`: root = subkey, role of the image, every
//! version). The domains differ from the verity and the update-manifest domains, so none of those
//! signatures is ever a start-image signature although the same key may make them. The format `UKS1`
//! (one key, 128 bytes) is no longer accepted. No allocation: the loader has no heap.

use crate::kerncert::{self, CERT_LEN};
use crate::pe;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

/// Magic of the trailer.
pub const MAGIC: [u8; 4] = *b"UKS2";
/// Domain of the subkey's signature.
pub const DOMAIN: &[u8] = b"ultar-startbild-v2\n";
/// Bytes of the trailer.
pub const TRAILER_LEN: usize = 256;
/// Where the certificate starts.
const CERT_AT: usize = 56;
/// Signed part of the trailer (everything before the subkey's signature).
const SIGNED_LEN: usize = CERT_AT + CERT_LEN;
/// Where the reserved zero bytes start.
const RESERVED_AT: usize = SIGNED_LEN + 64;
/// Most root keys a build trusts.
pub const MAX_KEYS: usize = 8;

/// What the image is signed as. A slot kernel is never taken as the rescue image or the other way
/// round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The kernel of a slot (`ultar-kernel-a|b`).
    Kernel,
    /// The rescue image (`\EFI\ULTAR\RESCUE.EFI`).
    Rescue,
    /// The `verity.conf` of a system image ([`crate::sign`]): only in certificates, never in a trailer.
    System,
}

impl Role {
    fn byte(self) -> u8 {
        match self {
            Role::Kernel => 1,
            Role::Rescue => 2,
            // no trailer byte: `from_byte` knows none, so such a trailer is refused as malformed
            Role::System => 0,
        }
    }
    fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Role::Kernel),
            2 => Some(Role::Rescue),
            _ => None,
        }
    }
    /// The bit of the role in a certificate's role mask.
    pub fn bit(self) -> u8 {
        match self {
            Role::Kernel => kerncert::ROLE_KERNEL,
            Role::Rescue => kerncert::ROLE_RESCUE,
            Role::System => kerncert::ROLE_SYSTEM,
        }
    }
    /// The word used by the tools (`kernel`, `rescue`, `system`).
    pub fn name(self) -> &'static str {
        match self {
            Role::Kernel => "kernel",
            Role::Rescue => "rescue",
            Role::System => "system",
        }
    }
    /// The role named `kernel`, `rescue` or `system`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "kernel" => Some(Role::Kernel),
            "rescue" => Some(Role::Rescue),
            "system" => Some(Role::System),
            _ => None,
        }
    }
}

/// Why an image is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernSigError {
    /// The PE headers are unusable (no image to check).
    Image,
    /// The bytes end before the trailer does.
    Truncated,
    /// No trailer (zero bytes, the old `UKS1` or anything else instead of `UKS2`): not signed.
    Missing,
    /// A trailer that is not of the form above (role, zero bytes, reserved bytes).
    Malformed,
    /// Signed for the other role.
    WrongRole,
    /// The trailer names another image length.
    Length,
    /// The certificate is not of its form (magic, zero bytes, role mask, empty version range).
    CertMalformed,
    /// The certificate does not allow the subkey this role.
    CertRole,
    /// The version is outside the certificate's version range.
    CertRange,
    /// This build trusts no root.
    NoTrustedKeys,
    /// The certificate names a root this build does not trust.
    UnknownRoot,
    /// The root's signature does not match the certificate.
    BadCertSignature,
    /// The subkey or the root is on the revocation list.
    Revoked,
    /// The built-in revocation list is unusable (nothing is started).
    RevocationList,
    /// The subkey's signature does not match the trailer.
    BadSignature,
    /// The image is not the one that was signed.
    ImageChanged,
}

impl KernSigError {
    /// A short reason (one word, ASCII: the firmware console of the loader prints it).
    pub fn text(self) -> &'static str {
        match self {
            KernSigError::Image => "no-pe-image",
            KernSigError::Truncated => "truncated",
            KernSigError::Missing => "unsigned",
            KernSigError::Malformed => "malformed-signature",
            KernSigError::WrongRole => "wrong-role",
            KernSigError::Length => "wrong-length",
            KernSigError::CertMalformed => "malformed-cert",
            KernSigError::CertRole => "cert-role",
            KernSigError::CertRange => "cert-range",
            KernSigError::NoTrustedKeys => "no-trusted-key",
            KernSigError::UnknownRoot => "unknown-root",
            KernSigError::BadCertSignature => "bad-cert-signature",
            KernSigError::Revoked => "revoked-key",
            KernSigError::RevocationList => "bad-revocation-list",
            KernSigError::BadSignature => "bad-signature",
            KernSigError::ImageChanged => "image-changed",
        }
    }
}

/// What a valid trailer says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signed {
    /// Length of the PE image.
    pub len: usize,
    /// The version that was signed.
    pub version: u64,
    /// Key id of the subkey that signed.
    pub key_id: [u8; 8],
    /// Key id of the root that issued the certificate.
    pub root_id: [u8; 8],
    /// Role mask of the certificate.
    pub roles: u8,
    /// Version range of the certificate.
    pub valid_from: u64,
    /// Last version of the certificate (inclusive).
    pub valid_until: u64,
}

/// The trusted root keys of a build (fixed capacity, no heap).
#[derive(Debug, Clone, Copy)]
pub struct Keys {
    keys: [[u8; 32]; MAX_KEYS],
    n: usize,
}

impl Keys {
    /// No key.
    pub const fn empty() -> Self {
        Keys {
            keys: [[0; 32]; MAX_KEYS],
            n: 0,
        }
    }

    /// The built-in roots of the start chain (`ultar-secure/keys/boot-root.ed25519`); `lab` adds
    /// the open development key.
    pub fn builtin(lab: bool) -> Self {
        let mut k = Keys::empty();
        k.add_text(crate::BOOT_ROOTS);
        if lab {
            k.add_text(crate::LAB_KEYS);
        }
        k
    }

    /// Adds the keys of `text` (one per line, 64 hex digits; empty and `#` lines do not count).
    /// `false` when a line is not a key or there are more than [`MAX_KEYS`]; then nothing of the
    /// text is added.
    pub fn add_text(&mut self, text: &str) -> bool {
        let mut next = *self;
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut key = [0u8; 32];
            if !crate::hex::decode_into(line, &mut key) || !next.add(key) {
                return false;
            }
        }
        *self = next;
        true
    }

    /// Adds one key; `false` when full.
    pub fn add(&mut self, key: [u8; 32]) -> bool {
        if self.n == MAX_KEYS {
            return false;
        }
        self.keys[self.n] = key;
        self.n += 1;
        true
    }

    /// The keys.
    pub fn as_slice(&self) -> &[[u8; 32]] {
        &self.keys[..self.n]
    }
}

/// First 8 bytes of SHA-256(key).
pub fn key_id(key: &[u8; 32]) -> [u8; 8] {
    let d = Sha256::digest(key);
    let mut id = [0u8; 8];
    id.copy_from_slice(&d[..8]);
    id
}

fn le64(b: &[u8]) -> u64 {
    let mut x = [0u8; 8];
    x.copy_from_slice(&b[..8]);
    u64::from_le_bytes(x)
}

fn signed_message(head: &[u8]) -> [u8; DOMAIN.len() + SIGNED_LEN] {
    let mut m = [0u8; DOMAIN.len() + SIGNED_LEN];
    m[..DOMAIN.len()].copy_from_slice(DOMAIN);
    m[DOMAIN.len()..].copy_from_slice(&head[..SIGNED_LEN]);
    m
}

/// The form of the trailer outside the certificate: magic, role, zero bytes, length. Returns the
/// signed version.
fn check_form(t: &[u8; TRAILER_LEN], role: Role, image_len: usize) -> Result<u64, KernSigError> {
    if t[..4] != MAGIC {
        return Err(KernSigError::Missing);
    }
    let signed_role = Role::from_byte(t[4]).ok_or(KernSigError::Malformed)?;
    if t[5..8] != [0, 0, 0] || t[RESERVED_AT..].iter().any(|b| *b != 0) {
        return Err(KernSigError::Malformed);
    }
    if signed_role != role {
        return Err(KernSigError::WrongRole);
    }
    if le64(&t[8..16]) != image_len as u64 {
        return Err(KernSigError::Length);
    }
    Ok(le64(&t[16..24]))
}

/// Checks `trailer` against `image` (exactly the bytes the firmware will get), the expected
/// `role`, the trusted `roots` and the built-in revocation list.
pub fn verify(
    image: &[u8],
    trailer: &[u8],
    role: Role,
    roots: &[[u8; 32]],
) -> Result<Signed, KernSigError> {
    let revoked = kerncert::Revoked::builtin().ok_or(KernSigError::RevocationList)?;
    verify_with(image, trailer, role, roots, revoked.as_slice())
}

/// [`verify`] with the revocation list `revoked` (key ids of subkeys or roots).
pub fn verify_with(
    image: &[u8],
    trailer: &[u8],
    role: Role,
    roots: &[[u8; 32]],
    revoked: &[[u8; 8]],
) -> Result<Signed, KernSigError> {
    let t: &[u8; TRAILER_LEN] = trailer.try_into().map_err(|_| KernSigError::Truncated)?;
    let version = check_form(t, role, image.len())?;
    let cert: &[u8; CERT_LEN] = t[CERT_AT..SIGNED_LEN]
        .try_into()
        .map_err(|_| KernSigError::Malformed)?;
    let cert = kerncert::check(cert, role, version, roots)?;
    let id = key_id(&cert.subkey);
    if revoked.iter().any(|r| *r == id || *r == cert.root_id) {
        return Err(KernSigError::Revoked);
    }
    let key = VerifyingKey::from_bytes(&cert.subkey).map_err(|_| KernSigError::CertMalformed)?;
    let signature = Signature::from_bytes(
        t[SIGNED_LEN..RESERVED_AT]
            .try_into()
            .map_err(|_| KernSigError::Malformed)?,
    );
    key.verify_strict(&signed_message(t), &signature)
        .map_err(|_| KernSigError::BadSignature)?;
    if Sha256::digest(image)[..] != t[24..56] {
        return Err(KernSigError::ImageChanged);
    }
    Ok(Signed {
        len: image.len(),
        version,
        key_id: id,
        root_id: cert.root_id,
        roles: cert.roles,
        valid_from: cert.valid_from,
        valid_until: cert.valid_until,
    })
}

/// The PE image length of `region` (a kernel partition, a file) and whether its trailer fits:
/// `Ok(len)` when `region` holds at least `len + TRAILER_LEN` bytes.
pub fn locate(region: &[u8]) -> Result<usize, KernSigError> {
    let head = &region[..region.len().min(pe::HEADER_READ)];
    let len = pe::image_len(head, pe::MACHINE).map_err(|_| KernSigError::Image)?;
    let len = usize::try_from(len).map_err(|_| KernSigError::Truncated)?;
    match len.checked_add(TRAILER_LEN) {
        Some(end) if end <= region.len() => Ok(len),
        _ => Err(KernSigError::Truncated),
    }
}

/// [`locate`] and [`verify`] in one: `region` starts with the PE image and holds its trailer.
pub fn check(region: &[u8], role: Role, roots: &[[u8; 32]]) -> Result<Signed, KernSigError> {
    let len = locate(region)?;
    verify(&region[..len], &region[len..len + TRAILER_LEN], role, roots)
}

/// The public key of `secret` (tools, tests).
pub fn public_key(secret: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}

/// The trailer for `image` signed with the subkey `secret` under the certificate `cert` (build
/// tool, release server, tests). `cert` must name the public key of `secret`.
pub fn trailer_with(
    image: &[u8],
    role: Role,
    version: u64,
    secret: &[u8; 32],
    cert: &[u8; CERT_LEN],
) -> [u8; TRAILER_LEN] {
    let key = SigningKey::from_bytes(secret);
    let t: Result<_, core::convert::Infallible> =
        trailer_by(image, role, version, cert, |m| Ok(key.sign(m).to_bytes()));
    match t {
        Ok(t) => t,
        Err(never) => match never {},
    }
}

/// [`trailer_with`] with the signature made by `sign` (an external signer holds the subkey:
/// `uverity-mk kern-sign --key ext:<name>`). `cert` must name the signer's public key; the tool
/// checks the trailer with [`verify`] before it writes it.
pub fn trailer_by<E>(
    image: &[u8],
    role: Role,
    version: u64,
    cert: &[u8; CERT_LEN],
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>,
) -> Result<[u8; TRAILER_LEN], E> {
    let mut t = [0u8; TRAILER_LEN];
    t[..4].copy_from_slice(&MAGIC);
    t[4] = role.byte();
    t[8..16].copy_from_slice(&(image.len() as u64).to_le_bytes());
    t[16..24].copy_from_slice(&version.to_le_bytes());
    t[24..56].copy_from_slice(&Sha256::digest(image));
    t[CERT_AT..SIGNED_LEN].copy_from_slice(cert);
    let s = sign(&signed_message(&t))?;
    t[SIGNED_LEN..RESERVED_AT].copy_from_slice(&s);
    Ok(t)
}

/// The trailer for `image` signed with `secret` as its own root: a certificate of `secret` for
/// `secret`, the role of the image, every version (laboratory, tests; valid where `secret`'s public
/// key is a trusted root).
pub fn trailer(image: &[u8], role: Role, version: u64, secret: &[u8; 32]) -> [u8; TRAILER_LEN] {
    let cert = kerncert::certificate(secret, &public_key(secret), role.bit(), 0, u64::MAX);
    trailer_with(image, role, version, secret, &cert)
}

#[cfg(test)]
#[path = "kernsig_tests.rs"]
mod tests;
