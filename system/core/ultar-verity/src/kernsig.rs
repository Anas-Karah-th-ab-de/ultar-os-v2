//! The signature of a start image: the kernel of a slot (`ultar-kernel-a|b`) and the rescue image
//! (`\EFI\ULTAR\RESCUE.EFI`). The A/B loader checks it before it hands the image to the firmware
//! (`docs/integration/boot-ab.md`); an image without a valid signature is never started.
//!
//! The signature is a trailer of [`TRAILER_LEN`] bytes right behind the PE image (whose length the
//! PE headers give, [`crate::pe::image_len`]):
//!
//! ```text
//! 0   "UKS1"
//! 4   role (1 = slot kernel, 2 = rescue image), 3 zero bytes
//! 8   u64 LE  length of the PE image (the bytes the firmware gets)
//! 16  u64 LE  version (the release number, as rollback_index of verity.conf; shown, not compared)
//! 24  SHA-256 of the PE image
//! 56  key id: first 8 bytes of SHA-256(public key)
//! 64  Ed25519 signature over DOMAIN ‖ bytes 0..56
//! ```
//!
//! The keys are those of the verity signature (`sign`): the release key from
//! `rootfs/etc/ultar/update-keys/km-code-craft.ed25519`, and in a laboratory build only the open
//! development key. The domain differs from the verity and the update-manifest domains, so none of
//! those signatures is ever a start-image signature although the same key makes them. No
//! allocation: the loader has no heap.

use crate::pe;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

/// Magic of the trailer.
pub const MAGIC: [u8; 4] = *b"UKS1";
/// Domain of the signature.
pub const DOMAIN: &[u8] = b"ultar-startbild-v1\n";
/// Bytes of the trailer.
pub const TRAILER_LEN: usize = 128;
/// Signed part of the trailer (everything before the key id).
const SIGNED_LEN: usize = 56;
/// Most keys a build trusts.
pub const MAX_KEYS: usize = 8;

/// What the image is signed as. A slot kernel is never taken as the rescue image or the other way
/// round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The kernel of a slot (`ultar-kernel-a|b`).
    Kernel,
    /// The rescue image (`\EFI\ULTAR\RESCUE.EFI`).
    Rescue,
}

impl Role {
    fn byte(self) -> u8 {
        match self {
            Role::Kernel => 1,
            Role::Rescue => 2,
        }
    }
    fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Role::Kernel),
            2 => Some(Role::Rescue),
            _ => None,
        }
    }
    /// The word used by the tools (`kernel`, `rescue`).
    pub fn name(self) -> &'static str {
        match self {
            Role::Kernel => "kernel",
            Role::Rescue => "rescue",
        }
    }
    /// The role named `kernel` or `rescue`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "kernel" => Some(Role::Kernel),
            "rescue" => Some(Role::Rescue),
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
    /// No trailer (zero bytes or anything else instead of `UKS1`): the image is not signed.
    Missing,
    /// A trailer that is not of the form above.
    Malformed,
    /// Signed for the other role.
    WrongRole,
    /// The trailer names another image length.
    Length,
    /// This build trusts no key.
    NoTrustedKeys,
    /// Signed by a key this build does not trust.
    UnknownKey,
    /// The signature does not match the trailer.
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
            KernSigError::NoTrustedKeys => "no-trusted-key",
            KernSigError::UnknownKey => "unknown-key",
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
    /// Key id of the signer.
    pub key_id: [u8; 8],
}

/// The trusted public keys of a build (fixed capacity, no heap).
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

    /// The built-in keys: the release key; `lab` adds the open development key.
    pub fn builtin(lab: bool) -> Self {
        let mut k = Keys::empty();
        k.add_text(crate::RELEASE_KEYS);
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

/// Checks `trailer` against `image` (exactly the bytes the firmware will get), the expected
/// `role` and `keys`.
pub fn verify(
    image: &[u8],
    trailer: &[u8],
    role: Role,
    keys: &[[u8; 32]],
) -> Result<Signed, KernSigError> {
    let t: &[u8; TRAILER_LEN] = trailer.try_into().map_err(|_| KernSigError::Truncated)?;
    if t[..4] != MAGIC {
        return Err(KernSigError::Missing);
    }
    let signed_role = Role::from_byte(t[4]).ok_or(KernSigError::Malformed)?;
    if t[5..8] != [0, 0, 0] {
        return Err(KernSigError::Malformed);
    }
    if signed_role != role {
        return Err(KernSigError::WrongRole);
    }
    if le64(&t[8..16]) != image.len() as u64 {
        return Err(KernSigError::Length);
    }
    if keys.is_empty() {
        return Err(KernSigError::NoTrustedKeys);
    }
    let mut id = [0u8; 8];
    id.copy_from_slice(&t[56..64]);
    let key = keys
        .iter()
        .find(|k| key_id(k) == id)
        .ok_or(KernSigError::UnknownKey)?;
    let key = VerifyingKey::from_bytes(key).map_err(|_| KernSigError::UnknownKey)?;
    let signature = Signature::from_slice(&t[64..]).map_err(|_| KernSigError::Malformed)?;
    key.verify_strict(&signed_message(t), &signature)
        .map_err(|_| KernSigError::BadSignature)?;
    if Sha256::digest(image)[..] != t[24..56] {
        return Err(KernSigError::ImageChanged);
    }
    Ok(Signed {
        len: image.len(),
        version: le64(&t[16..24]),
        key_id: id,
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
pub fn check(region: &[u8], role: Role, keys: &[[u8; 32]]) -> Result<Signed, KernSigError> {
    let len = locate(region)?;
    verify(&region[..len], &region[len..len + TRAILER_LEN], role, keys)
}

/// The public key of `secret` (tools, tests).
pub fn public_key(secret: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(secret).verifying_key().to_bytes()
}

/// The trailer for `image` signed with `secret` (build tool, release server, tests).
pub fn trailer(image: &[u8], role: Role, version: u64, secret: &[u8; 32]) -> [u8; TRAILER_LEN] {
    let key = SigningKey::from_bytes(secret);
    let mut t = [0u8; TRAILER_LEN];
    t[..4].copy_from_slice(&MAGIC);
    t[4] = role.byte();
    t[8..16].copy_from_slice(&(image.len() as u64).to_le_bytes());
    t[16..24].copy_from_slice(&version.to_le_bytes());
    t[24..56].copy_from_slice(&Sha256::digest(image));
    t[56..64].copy_from_slice(&key_id(&key.verifying_key().to_bytes()));
    let s = key.sign(&signed_message(&t));
    t[64..].copy_from_slice(&s.to_bytes());
    t
}

#[cfg(test)]
#[path = "kernsig_tests.rs"]
mod tests;
