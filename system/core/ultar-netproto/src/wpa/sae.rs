//! SAE, the password exchange of WPA3-Personal (IEEE 802.11-2016 12.4), as the side that starts
//! it: group 19 (NIST P-256), password element by "hunting and pecking" (12.4.4.2.2), commit and
//! confirm, the PMK for the 4-way handshake that follows.
//!
//! The curve arithmetic comes from the RustCrypto crate `p256`; this module only puts the
//! protocol on top. Every value of the peer is checked before use (scalar in range, element on the
//! curve, neither a reflection of our own); the confirm is compared in constant time. The state is
//! a machine fed with the bodies of authentication frames (after algorithm, transaction and
//! status); the caller owns the frames and the retransmissions.

use super::keys::{hmac_sha256, kdf_sha256, Pmk};
use super::WpaError;
use crate::Mac;
use p256::elliptic_curve::ops::Reduce;
use p256::elliptic_curve::point::DecompressPoint;
use p256::elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint};
use p256::elliptic_curve::subtle::Choice;
use p256::elliptic_curve::PrimeField;
use p256::{AffinePoint, EncodedPoint, FieldBytes, ProjectivePoint, Scalar, U256};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

/// Authentication algorithm number of SAE.
pub const ALGORITHM: u16 = 3;
/// The finite cyclic group used: 19, the 256-bit random ECP group.
pub const GROUP: u16 = 19;
/// Status "anti-clogging token required".
pub const STATUS_TOKEN_REQUIRED: u16 = 76;
/// Longest anti-clogging token accepted.
pub const MAX_TOKEN: usize = 256;
/// Password elements are searched for at least this many rounds whatever the password (so the
/// time does not tell how early one was found), and for at most 255.
const MIN_ROUNDS: u8 = 40;
/// The prime of P-256.
const PRIME: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
];

/// What the caller does after a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum SaeStep {
    /// Send an authentication frame (algorithm 3, status 0) with this transaction number and body.
    Send {
        /// Transaction sequence number (1 commit, 2 confirm).
        transaction: u16,
        /// The frame body after the fixed fields.
        body: Vec<u8>,
    },
    /// The exchange succeeded: the PMK and its identifier.
    Done {
        /// The pairwise master key.
        pmk: Pmk,
        /// The PMKID (the access point names it in message 1 of the 4-way handshake).
        pmkid: [u8; 16],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Committed,
    Confirmed,
    Done,
}

/// One SAE exchange with one access point.
pub struct Sae {
    pwe: ProjectivePoint,
    rand: Scalar,
    scalar: Scalar,
    element: [u8; 64],
    kck: [u8; 32],
    pmk: [u8; 32],
    pmkid: [u8; 16],
    peer: Option<([u8; 32], [u8; 64])>,
    phase: Phase,
}

impl Drop for Sae {
    fn drop(&mut self) {
        self.rand.zeroize();
        self.kck.zeroize();
        self.pmk.zeroize();
    }
}

impl std::fmt::Debug for Sae {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sae {{ phase: {:?}, .. }}", self.phase)
    }
}

fn field(b: &[u8]) -> FieldBytes {
    let mut f = FieldBytes::default();
    f.copy_from_slice(&b[..32]);
    f
}

/// A scalar of the exchange from 32 random bytes: reduced into the group order, refused if 0 or 1.
fn secret_scalar(random: &[u8]) -> Result<Scalar, WpaError> {
    let s = <Scalar as Reduce<U256>>::reduce_bytes(&field(random));
    if s == Scalar::ZERO || s == Scalar::ONE {
        return Err(WpaError::BadSae);
    }
    Ok(s)
}

/// The x and y coordinates of a point (64 bytes); the point at infinity has none.
fn coordinates(p: &ProjectivePoint) -> Option<[u8; 64]> {
    let e = p.to_affine().to_encoded_point(false);
    let mut out = [0u8; 64];
    out[..32].copy_from_slice(e.x()?);
    out[32..].copy_from_slice(e.y()?);
    Some(out)
}

/// The password element of `password` between the two stations (12.4.4.2.2).
fn password_element(password: &[u8], a: &Mac, b: &Mac) -> Result<ProjectivePoint, WpaError> {
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    let mut key = [0u8; 12];
    key[..6].copy_from_slice(hi);
    key[6..].copy_from_slice(lo);
    let mut found: Option<AffinePoint> = None;
    for counter in 1..=u8::MAX {
        let mut seed = hmac_sha256(&key, &[password, &[counter]]);
        let mut value = [0u8; 32];
        kdf_sha256(&seed, b"SAE Hunting and Pecking", &PRIME, &mut value);
        // a value that is no x coordinate (not below the prime, or no point with it) gives none
        let odd = Choice::from(seed[31] & 1);
        let point: Option<AffinePoint> = AffinePoint::decompress(&field(&value), odd).into();
        if found.is_none() {
            found = point;
        }
        seed.zeroize();
        value.zeroize();
        if counter >= MIN_ROUNDS && found.is_some() {
            break;
        }
    }
    found.map(ProjectivePoint::from).ok_or(WpaError::BadSae)
}

impl Sae {
    /// Starts an exchange of `own` with the access point `peer` for `password` (as typed; not
    /// empty). `random` are 64 fresh random bytes.
    pub fn new(password: &[u8], own: Mac, peer: Mac, random: &[u8; 64]) -> Result<Sae, WpaError> {
        if password.is_empty() {
            return Err(WpaError::BadPassphrase);
        }
        let pwe = password_element(password, &own, &peer)?;
        let rand = secret_scalar(&random[..32])?;
        let mut mask = secret_scalar(&random[32..])?;
        let scalar = rand + mask;
        let element = coordinates(&-(pwe * mask));
        mask.zeroize();
        if scalar == Scalar::ZERO || scalar == Scalar::ONE {
            return Err(WpaError::BadSae);
        }
        Ok(Sae {
            pwe,
            rand,
            scalar,
            element: element.ok_or(WpaError::BadSae)?,
            kck: [0; 32],
            pmk: [0; 32],
            pmkid: [0; 16],
            peer: None,
            phase: Phase::Committed,
        })
    }

    /// The body of the commit frame (transaction 1), with the access point's anti-clogging
    /// token if it asked for one.
    pub fn commit(&self, token: Option<&[u8]>) -> Vec<u8> {
        let mut b = Vec::with_capacity(98 + token.map_or(0, <[u8]>::len));
        b.extend_from_slice(&GROUP.to_le_bytes());
        b.extend_from_slice(token.unwrap_or(&[]));
        b.extend_from_slice(&self.scalar.to_repr());
        b.extend_from_slice(&self.element);
        b
    }

    /// Handles the body of an SAE authentication frame of the access point with its transaction
    /// number and status. An error means: the exchange failed ([`WpaError::SaeConfirm`]: most
    /// likely a wrong password) or the frame is dropped ([`WpaError::Unexpected`]).
    pub fn receive(
        &mut self,
        transaction: u16,
        status: u16,
        body: &[u8],
    ) -> Result<SaeStep, WpaError> {
        match (transaction, status, self.phase) {
            (1, STATUS_TOKEN_REQUIRED, Phase::Committed) => self.token(body),
            (1, 0, Phase::Committed) => self.peer_commit(body),
            (2, 0, Phase::Confirmed) => self.peer_confirm(body),
            (_, 0 | STATUS_TOKEN_REQUIRED, _) => Err(WpaError::Unexpected),
            _ => Err(WpaError::BadSae),
        }
    }

    fn token(&self, body: &[u8]) -> Result<SaeStep, WpaError> {
        let token = match body {
            [g0, g1, token @ ..] if [*g0, *g1] == GROUP.to_le_bytes() && !token.is_empty() => token,
            _ => return Err(WpaError::BadSae),
        };
        if token.len() > MAX_TOKEN {
            return Err(WpaError::BadSae);
        }
        Ok(SaeStep::Send {
            transaction: 1,
            body: self.commit(Some(token)),
        })
    }

    fn peer_commit(&mut self, body: &[u8]) -> Result<SaeStep, WpaError> {
        if body.len() < 98 || body[..2] != GROUP.to_le_bytes() {
            return Err(WpaError::BadSae);
        }
        let (scalar_bytes, element_bytes) = (&body[2..34], &body[34..98]);
        let peer_scalar: Option<Scalar> = Scalar::from_repr(field(scalar_bytes)).into();
        let peer_scalar = peer_scalar
            .filter(|s| *s != Scalar::ZERO && *s != Scalar::ONE)
            .ok_or(WpaError::BadSae)?;
        let encoded = EncodedPoint::from_affine_coordinates(
            &field(element_bytes),
            &field(&element_bytes[32..]),
            false,
        );
        let peer_element: Option<AffinePoint> = AffinePoint::from_encoded_point(&encoded).into();
        let peer_element = peer_element.ok_or(WpaError::BadSae)?;
        // a reflection of our own commit proves nothing about the password
        if peer_scalar == self.scalar || element_bytes == self.element {
            return Err(WpaError::BadSae);
        }
        let shared = (self.pwe * peer_scalar + ProjectivePoint::from(peer_element)) * self.rand;
        let mut k = coordinates(&shared).ok_or(WpaError::BadSae)?;
        let mut keyseed = hmac_sha256(&[0u8; 32], &[&k[..32]]);
        k.zeroize();
        let sum = (self.scalar + peer_scalar).to_repr();
        let mut keys = [0u8; 64];
        kdf_sha256(&keyseed, b"SAE KCK and PMK", &sum, &mut keys);
        keyseed.zeroize();
        self.kck.copy_from_slice(&keys[..32]);
        self.pmk.copy_from_slice(&keys[32..]);
        keys.zeroize();
        self.pmkid.copy_from_slice(&sum[..16]);
        let mut peer = ([0u8; 32], [0u8; 64]);
        peer.0.copy_from_slice(scalar_bytes);
        peer.1.copy_from_slice(element_bytes);
        self.peer = Some(peer);
        self.phase = Phase::Confirmed;
        // send-confirm counter 1
        let count = 1u16.to_le_bytes();
        let confirm = hmac_sha256(
            &self.kck,
            &[
                &count,
                &self.scalar.to_repr(),
                &self.element,
                &peer.0,
                &peer.1,
            ],
        );
        let mut out = count.to_vec();
        out.extend_from_slice(&confirm);
        Ok(SaeStep::Send {
            transaction: 2,
            body: out,
        })
    }

    fn peer_confirm(&mut self, body: &[u8]) -> Result<SaeStep, WpaError> {
        let (Some(peer), true) = (self.peer.as_ref(), body.len() >= 34) else {
            return Err(WpaError::BadSae);
        };
        let expected = hmac_sha256(
            &self.kck,
            &[
                &body[..2],
                &peer.0,
                &peer.1,
                &self.scalar.to_repr(),
                &self.element,
            ],
        );
        if !bool::from(expected.ct_eq(&body[2..34])) {
            return Err(WpaError::SaeConfirm);
        }
        self.phase = Phase::Done;
        Ok(SaeStep::Done {
            pmk: Pmk::from_bytes(self.pmk),
            pmkid: self.pmkid,
        })
    }
}

#[cfg(test)]
#[path = "sae_tests.rs"]
mod tests;
