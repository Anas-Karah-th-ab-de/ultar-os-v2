//! The certificate of a start-image signature (`kernsig`, trailer `UKS2`): a root key of the start
//! chain allows a subkey to sign start images of some roles within a range of versions.
//!
//! ```text
//! 0   "UKC1"
//! 4   role mask (bit 0 = slot kernel, bit 1 = rescue image; or bit 2 alone = verity.conf of a system
//!     image, `sign`), 3 zero bytes
//! 8   u64 LE  first version the subkey may sign
//! 16  u64 LE  last version the subkey may sign (inclusive)
//! 24  public subkey (32 bytes)
//! 56  key id of the root: first 8 bytes of SHA-256(root public key)
//! 64  Ed25519 signature of the root over CERT_DOMAIN ‖ bytes 0..64
//! ```
//!
//! There is no clock in the loader, so a certificate does not expire by date: it covers a range of
//! versions. The loader's rollback floor only rises; once it is above the last version of a
//! certificate, no image signed with that subkey starts any more. Besides, [`Revoked`] lists key ids
//! a loader refuses (built in: `ultar-secure/keys/boot-revoked.keyids`). No allocation.

use crate::kernsig::{key_id, KernSigError, Role};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

/// Magic of the certificate.
pub const CERT_MAGIC: [u8; 4] = *b"UKC1";
/// Domain of the root's signature (differs from every other domain of the repository).
pub const CERT_DOMAIN: &[u8] = b"ultar-startzert-v1\n";
/// Bytes of the certificate.
pub const CERT_LEN: usize = 128;
/// Signed part of the certificate.
const CERT_SIGNED_LEN: usize = 64;
/// Role mask bit of a slot kernel.
pub const ROLE_KERNEL: u8 = 1;
/// Role mask bit of the rescue image.
pub const ROLE_RESCUE: u8 = 2;
/// Role mask bit of the signature over a system image's `verity.conf` ([`crate::sign`], `UVR2`). It stands
/// alone: a subkey that signs system partitions never signs kernels (OFFEN-PLAN 7.34 b).
pub const ROLE_SYSTEM: u8 = 4;
const ROLES_ALL: u8 = ROLE_KERNEL | ROLE_RESCUE;
/// Most key ids a revocation list holds.
pub const MAX_REVOKED: usize = 32;

/// What a certificate says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cert {
    /// Role mask ([`ROLE_KERNEL`], [`ROLE_RESCUE`]).
    pub roles: u8,
    /// First version the subkey may sign.
    pub valid_from: u64,
    /// Last version the subkey may sign (inclusive).
    pub valid_until: u64,
    /// The public subkey.
    pub subkey: [u8; 32],
    /// Key id of the root that issued it.
    pub root_id: [u8; 8],
}

fn le64(b: &[u8]) -> u64 {
    let mut x = [0u8; 8];
    x.copy_from_slice(&b[..8]);
    u64::from_le_bytes(x)
}

fn signed_message(c: &[u8]) -> [u8; CERT_DOMAIN.len() + CERT_SIGNED_LEN] {
    let mut m = [0u8; CERT_DOMAIN.len() + CERT_SIGNED_LEN];
    m[..CERT_DOMAIN.len()].copy_from_slice(CERT_DOMAIN);
    m[CERT_DOMAIN.len()..].copy_from_slice(&c[..CERT_SIGNED_LEN]);
    m
}

impl Cert {
    /// The fields of `c`, checked for form only (no signature): magic, zero bytes, a role mask of
    /// known bits, a range that is not empty.
    pub fn parse(c: &[u8; CERT_LEN]) -> Result<Cert, KernSigError> {
        let roles = c[4];
        let cert = Cert {
            roles,
            valid_from: le64(&c[8..16]),
            valid_until: le64(&c[16..24]),
            subkey: c[24..56]
                .try_into()
                .map_err(|_| KernSigError::CertMalformed)?,
            root_id: c[56..64]
                .try_into()
                .map_err(|_| KernSigError::CertMalformed)?,
        };
        let form = c[..4] == CERT_MAGIC
            && c[5..8] == [0, 0, 0]
            && roles != 0
            && (roles & !ROLES_ALL == 0 || roles == ROLE_SYSTEM)
            && cert.valid_from <= cert.valid_until;
        if form {
            Ok(cert)
        } else {
            Err(KernSigError::CertMalformed)
        }
    }

    /// The subkey may sign an image of `role` at `version`.
    pub fn allows(&self, role: Role, version: u64) -> Result<(), KernSigError> {
        if self.roles & role.bit() == 0 {
            return Err(KernSigError::CertRole);
        }
        if version < self.valid_from || version > self.valid_until {
            return Err(KernSigError::CertRange);
        }
        Ok(())
    }
}

/// Checks the certificate `c` for an image of `role` at `version` against the trusted `roots`: form,
/// role, version range, root, root signature. Returns what it says.
pub fn check(
    c: &[u8; CERT_LEN],
    role: Role,
    version: u64,
    roots: &[[u8; 32]],
) -> Result<Cert, KernSigError> {
    let cert = Cert::parse(c)?;
    cert.allows(role, version)?;
    if roots.is_empty() {
        return Err(KernSigError::NoTrustedKeys);
    }
    let root = roots
        .iter()
        .find(|k| key_id(k) == cert.root_id)
        .ok_or(KernSigError::UnknownRoot)?;
    let root = VerifyingKey::from_bytes(root).map_err(|_| KernSigError::UnknownRoot)?;
    let signature = Signature::from_bytes(
        c[CERT_SIGNED_LEN..]
            .try_into()
            .map_err(|_| KernSigError::CertMalformed)?,
    );
    root.verify_strict(&signed_message(c), &signature)
        .map_err(|_| KernSigError::BadCertSignature)?;
    Ok(cert)
}

/// The certificate by which the root `root_secret` allows `subkey` to sign images of the roles in
/// `roles` with versions `valid_from..=valid_until` (tool `uverity-mk kern-cert`, tests).
pub fn certificate(
    root_secret: &[u8; 32],
    subkey: &[u8; 32],
    roles: u8,
    valid_from: u64,
    valid_until: u64,
) -> [u8; CERT_LEN] {
    let root = SigningKey::from_bytes(root_secret);
    let c: Result<_, core::convert::Infallible> = certificate_by(
        &root.verifying_key().to_bytes(),
        subkey,
        roles,
        valid_from,
        valid_until,
        |m| Ok(root.sign(m).to_bytes()),
    );
    match c {
        Ok(c) => c,
        Err(never) => match never {},
    }
}

/// [`certificate`] with the root's signature made by `sign` for the root key `root_public` (the
/// offline root in a key service: `uverity-mk kern-cert --root ext:boot-root`, key ceremony).
pub fn certificate_by<E>(
    root_public: &[u8; 32],
    subkey: &[u8; 32],
    roles: u8,
    valid_from: u64,
    valid_until: u64,
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], E>,
) -> Result<[u8; CERT_LEN], E> {
    let mut c = [0u8; CERT_LEN];
    c[..4].copy_from_slice(&CERT_MAGIC);
    c[4] = roles;
    c[8..16].copy_from_slice(&valid_from.to_le_bytes());
    c[16..24].copy_from_slice(&valid_until.to_le_bytes());
    c[24..56].copy_from_slice(subkey);
    c[56..64].copy_from_slice(&key_id(root_public));
    let s = sign(&signed_message(&c))?;
    c[CERT_SIGNED_LEN..].copy_from_slice(&s);
    Ok(c)
}

/// The role mask of a list like `kernel,rescue`, or of `system` alone; `None` for an empty list, an
/// unknown word or `system` beside another role.
pub fn roles_from_names(list: &str) -> Option<u8> {
    let mut mask = 0;
    for name in list.split(',').map(str::trim) {
        mask |= Role::from_name(name)?.bit();
    }
    (mask != 0 && (mask & ROLE_SYSTEM == 0 || mask == ROLE_SYSTEM)).then_some(mask)
}

/// Revoked key ids (fixed capacity, no heap).
#[derive(Debug, Clone, Copy)]
pub struct Revoked {
    ids: [[u8; 8]; MAX_REVOKED],
    n: usize,
}

impl Revoked {
    /// No id.
    pub const fn empty() -> Self {
        Revoked {
            ids: [[0; 8]; MAX_REVOKED],
            n: 0,
        }
    }

    /// The built-in list (`ultar-secure/keys/boot-revoked.keyids`); `None` when it is unusable
    /// (then the loader starts nothing: [`KernSigError::RevocationList`]).
    pub fn builtin() -> Option<Self> {
        let mut r = Revoked::empty();
        r.add_text(crate::BOOT_REVOKED).then_some(r)
    }

    /// Adds the ids of `text` (one per line, 16 hex digits; empty and `#` lines do not count).
    /// `false` when a line is not an id or there are more than [`MAX_REVOKED`]; then nothing of the
    /// text is added.
    pub fn add_text(&mut self, text: &str) -> bool {
        let mut next = *self;
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut id = [0u8; 8];
            if !crate::hex::decode_into(line, &mut id) || next.n == MAX_REVOKED {
                return false;
            }
            next.ids[next.n] = id;
            next.n += 1;
        }
        *self = next;
        true
    }

    /// The ids.
    pub fn as_slice(&self) -> &[[u8; 8]] {
        &self.ids[..self.n]
    }

    /// Whether the subkey of `cert` or the root that issued it is on the list.
    pub fn names(&self, cert: &Cert) -> bool {
        let id = key_id(&cert.subkey);
        self.as_slice()
            .iter()
            .any(|r| *r == id || *r == cert.root_id)
    }
}
