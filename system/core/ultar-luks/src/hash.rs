//! The hashes LUKS headers name: SHA-256 (what Ultar writes and `cryptsetup` prefers), SHA-512
//! and the SHA-1 of old LUKS1 volumes, for opening those only.

use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};

/// A hash by its name in the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    /// SHA-1.
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-512.
    Sha512,
}

impl Hash {
    /// The hash called `name`.
    pub fn named(name: &str) -> Option<Hash> {
        match name {
            "sha1" => Some(Hash::Sha1),
            "sha256" => Some(Hash::Sha256),
            "sha512" => Some(Hash::Sha512),
            _ => None,
        }
    }

    /// Bytes of its digest.
    pub fn size(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha512 => 64,
        }
    }

    /// `part` (at most one digest long) becomes the start of H(`index` as BE32 || `part`).
    pub fn diffuse(self, index: u32, part: &mut [u8]) {
        fn one<D: Digest>(index: u32, part: &mut [u8]) {
            let digest = D::new()
                .chain_update(index.to_be_bytes())
                .chain_update(&*part)
                .finalize();
            let n = part.len();
            part.copy_from_slice(&digest[..n]);
        }
        match self {
            Hash::Sha1 => one::<Sha1>(index, part),
            Hash::Sha256 => one::<Sha256>(index, part),
            Hash::Sha512 => one::<Sha512>(index, part),
        }
    }

    /// PBKDF2-HMAC with this hash.
    pub fn pbkdf2(self, secret: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
        match self {
            Hash::Sha1 => pbkdf2::pbkdf2_hmac::<Sha1>(secret, salt, iterations, out),
            Hash::Sha256 => pbkdf2::pbkdf2_hmac::<Sha256>(secret, salt, iterations, out),
            Hash::Sha512 => pbkdf2::pbkdf2_hmac::<Sha512>(secret, salt, iterations, out),
        }
    }
}
