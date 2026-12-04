//! The relay's check of a mesh key binding (`docs/DEVICE-IDENTITY.md` §4.1).
//!
//! A device's mesh key (X25519, the static key of its Noise channel) is vouched for by its
//! device key (Ed25519): a signature over `label ‖ 0 ‖ device key ‖ mesh key`. The relay
//! accepts a mesh key only with such a statement from a device key that is **active in the
//! account the token stands for** – and, for a device token, from exactly that device. A
//! stolen relay token alone therefore enters no key of the thief's choosing.
//!
//! The server vouches for nothing between devices: pairing with the code stays the anchor.
//!
//! The layout is the one of `ultar_cloud::identity::mesh_binding_message` (signing side) and
//! `ultar_mesh::binding` (checking side on the device). This crate is a workspace of its own
//! and shares no code with the device crates, so the layout is repeated here – as for the
//! transcripts in [`crate::identity`] – and held to the same bytes by one reference vector
//! (device key seed `[1; 32]`, mesh key `[7; 32]`, the Ed25519 signature is deterministic)
//! that the tests of all three crates carry, and by `server/cloud-e2e/tests/mesh_binding.rs`,
//! where the device client signs and this server checks.

use crate::devices::{self, DeviceState};
use crate::identity::{self, PopError, PUBLIC_KEY_BYTES, SIGNATURE_BYTES};
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::Connection;

/// Label that starts the signed statement and its wire form.
pub const LABEL: &str = "ultar-device-mesh-v1";
/// Length of a mesh key (X25519, public) in bytes.
pub const MESH_KEY_BYTES: usize = 32;
/// Longest accepted wire form (a valid one has 151 bytes).
pub const MAX_LINE_BYTES: usize = 160;

/// Why the relay refuses a mesh key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No statement was sent (a client from before the binding).
    Required,
    /// The statement is malformed, does not verify for this mesh key, or its device key is
    /// not an active device of the account (or not the device of the token).
    Invalid,
}

impl Refusal {
    /// The code clients act on.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Required => "binding_required",
            Refusal::Invalid => "binding_invalid",
        }
    }
}

/// A device key's statement about a mesh key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// The device key (Ed25519, public), checked to be a strong point.
    pub device: [u8; PUBLIC_KEY_BYTES],
    /// Its signature over the statement.
    pub proof: [u8; SIGNATURE_BYTES],
}

impl Binding {
    /// Parses the wire form `label ‖ ' ' ‖ device key ‖ ' ' ‖ signature` (base64url without
    /// padding; one trailing line feed is allowed, as in the binding file).
    pub fn parse(line: &str) -> Option<Self> {
        if line.len() > MAX_LINE_BYTES {
            return None;
        }
        let mut parts = line.strip_suffix('\n').unwrap_or(line).split(' ');
        let label = parts.next()?;
        let device = identity::parse_public_key(parts.next()?).ok()?;
        let proof = identity::parse_signature(parts.next()?).ok()?;
        (label == LABEL && parts.next().is_none()).then_some(Self { device, proof })
    }

    /// `label ‖ 0 ‖ device key ‖ mesh key` – what the device key signed.
    pub fn message(&self, mesh_key: &[u8; MESH_KEY_BYTES]) -> Vec<u8> {
        let mut out = Vec::with_capacity(LABEL.len() + 1 + PUBLIC_KEY_BYTES + MESH_KEY_BYTES);
        out.extend_from_slice(LABEL.as_bytes());
        out.push(0);
        out.extend_from_slice(&self.device);
        out.extend_from_slice(mesh_key);
        out
    }

    /// Verifies the statement for `mesh_key` (strict Ed25519: small-order keys and
    /// non-canonical signatures are refused).
    pub fn verify(&self, mesh_key: &[u8; MESH_KEY_BYTES]) -> Result<(), PopError> {
        let key = VerifyingKey::from_bytes(&self.device).map_err(|_| PopError::MalformedKey)?;
        if key.is_weak() {
            return Err(PopError::WeakKey);
        }
        key.verify_strict(&self.message(mesh_key), &Signature::from_bytes(&self.proof))
            .map_err(|_| PopError::BadSignature)
    }
}

/// Whom a bearer token stands for at the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    /// The account.
    pub account_id: i64,
    /// The device row, for a device token (`None`: an account token).
    pub device_row: Option<i64>,
}

/// The id of the device that vouches for the mesh key `mesh_key_hex` (64 lower-case hex
/// digits) with the statement `line`: an active device of the caller's account whose stored
/// key is the statement's key; for a device token, the token's own device.
pub fn vouching_device(
    conn: &Connection,
    caller: Caller,
    mesh_key_hex: &str,
    line: Option<&str>,
) -> Result<String, Refusal> {
    let line = line.filter(|l| !l.is_empty()).ok_or(Refusal::Required)?;
    let binding = Binding::parse(line).ok_or(Refusal::Invalid)?;
    let mut mesh_key = [0u8; MESH_KEY_BYTES];
    hex::decode_to_slice(mesh_key_hex, &mut mesh_key).map_err(|_| Refusal::Invalid)?;
    binding.verify(&mesh_key).map_err(|_| Refusal::Invalid)?;
    let device = devices::by_id(conn, &identity::device_id(&binding.device))
        .ok()
        .flatten()
        .ok_or(Refusal::Invalid)?;
    let vouches = device.account_id == caller.account_id
        && device.state == DeviceState::Active
        && device.public_key == Some(binding.device)
        && caller.device_row.is_none_or(|row| row == device.row);
    if vouches {
        Ok(device.device_id)
    } else {
        Err(Refusal::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
    use ed25519_dalek::{Signer, SigningKey};

    /// The reference vector of `ultar_cloud::identity::tests` and `ultar_mesh::binding::tests`:
    /// the signature of the device key with seed `[1; 32]` for the mesh key `[7; 32]`.
    const REFERENCE_PROOF: &str = concat!(
        "db4d138e55085f7ac4d207f45c991d90570e4c4fff265cf1016ece8c034aaacb",
        "bfcf52c8fb6833d5ddc00eee9378a019456cbda83a9ff1af6cd4bef47a026a0d"
    );

    fn signed(seed: u8, mesh_key: &[u8; 32]) -> Binding {
        let key = SigningKey::from_bytes(&[seed; 32]);
        let device = key.verifying_key().to_bytes();
        let mut message = b"ultar-device-mesh-v1\0".to_vec();
        message.extend_from_slice(&device);
        message.extend_from_slice(mesh_key);
        Binding {
            device,
            proof: key.sign(&message).to_bytes(),
        }
    }

    fn line(b: &Binding) -> String {
        format!("{LABEL} {} {}", B64.encode(b.device), B64.encode(b.proof))
    }

    #[test]
    fn the_reference_vector_verifies_and_the_layout_is_as_documented() {
        let binding = signed(1, &[7; 32]);
        assert_eq!(hex::encode(binding.proof), REFERENCE_PROOF);
        let message = binding.message(&[7; 32]);
        assert_eq!(message.len(), 20 + 1 + 32 + 32);
        assert_eq!(&message[..21], b"ultar-device-mesh-v1\0");
        assert_eq!(
            (&message[21..53], &message[53..]),
            (&binding.device[..], &[7u8; 32][..])
        );
        assert_eq!(binding.verify(&[7; 32]), Ok(()));
    }

    #[test]
    fn a_statement_holds_for_its_two_keys_only() {
        let binding = signed(1, &[7; 32]);
        assert_eq!(binding.verify(&[8; 32]), Err(PopError::BadSignature));
        let stranger = Binding {
            device: signed(2, &[7; 32]).device,
            ..binding.clone()
        };
        assert_eq!(stranger.verify(&[7; 32]), Err(PopError::BadSignature));
        let mut changed = binding.clone();
        changed.proof[10] ^= 1;
        assert_eq!(changed.verify(&[7; 32]), Err(PopError::BadSignature));
        let weak = Binding {
            device: [0; 32],
            proof: [0; 64],
        };
        assert!(weak.verify(&[7; 32]).is_err(), "a weak device key");
    }

    #[test]
    fn the_wire_form_is_parsed_strictly() {
        let binding = signed(1, &[7; 32]);
        let good = line(&binding);
        assert_eq!(good.len(), 151);
        assert_eq!(Binding::parse(&good), Some(binding.clone()));
        assert_eq!(Binding::parse(&format!("{good}\n")), Some(binding));
        let weak = format!(
            "{LABEL} {} {}",
            B64.encode([0u8; 32]),
            B64.encode([0u8; 64])
        );
        for bad in [
            good[..good.len() - 9].to_owned(),
            good.replacen(LABEL, "ultar-device-mesh-v2", 1),
            format!("{good} extra"),
            format!(" {good}"),
            good.replacen(' ', "  ", 1),
            format!("{good}\n\n"),
            weak,
            "x".repeat(4000),
            "ß".repeat(60),
            String::new(),
        ] {
            assert_eq!(Binding::parse(&bad), None, "{bad:?}");
        }
    }
}
