//! The relay's check of a mesh key binding (`docs/archiv/DEVICE-IDENTITY.md` §4.1).
//!
//! A device's mesh key (X25519, the static key of its Noise channel) is vouched for by its
//! device key (Ed25519): a signature over `label ‖ 0 ‖ device key ‖ mesh key`. The relay
//! accepts a mesh key only with such a statement from a device key that is **active in the
//! account the token stands for** – and, for a device token, from exactly that device. A
//! stolen relay token alone therefore enters no key of the thief's choosing.
//!
//! The statement holds 90 days from its signing (OFFEN-PLAN 6.3b, decision of the owner
//! 21.12.2026): `label ‖ 0 ‖ device key ‖ mesh key ‖ until (u64, big-endian)`. The relay refuses
//! one whose end has passed (`binding_expired`) or lies further ahead than 90 days and a day
//! (`binding_invalid`), and ends an admitted connection when its statement ends
//! ([`crate::verbund`]). The older form without an end (`ultar-device-mesh-v1`) counts until
//! [`V1_UNTIL`] (2027-03-21 00:00 UTC) and is refused as ended from then on.
//!
//! The server vouches for nothing between devices: pairing with the code stays the anchor.
//!
//! The layout is the one of `ultar_cloud::identity::mesh_binding_message` (signing side) and
//! `ultar_mesh::binding` (checking side on the device). This crate is a workspace of its own
//! and shares no code with the device crates, so the layout is repeated here – as for the
//! transcripts in [`crate::identity`] – and held to the same bytes by reference vectors
//! (device key seed `[1; 32]`, mesh key `[7; 32]`, until 2027-01-01 00:00 UTC; the Ed25519
//! signature is deterministic) that the tests of all three crates carry, and by
//! `server/cloud-e2e/tests/mesh_binding.rs`, where the device client signs and this server checks.

use crate::devices::{self, DeviceState};
use crate::identity::{self, PopError, PUBLIC_KEY_BYTES, SIGNATURE_BYTES};
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::Connection;

/// Label that starts the signed statement and its wire form.
pub const LABEL: &str = "ultar-device-mesh-v2";
/// Label of the older statement without an end.
pub const LABEL_V1: &str = "ultar-device-mesh-v1";
/// How long a statement holds from its signing (90 days).
pub const LIFETIME: u64 = 90 * 24 * 60 * 60;
/// Allowance for clocks that differ: an end later than `now + LIFETIME + SKEW` is refused.
pub const SKEW: u64 = 24 * 60 * 60;
/// The last moment (Unix seconds, 2027-03-21 00:00 UTC) a statement without an end counts.
pub const V1_UNTIL: u64 = 1_805_587_200;
/// Length of a mesh key (X25519, public) in bytes.
pub const MESH_KEY_BYTES: usize = 32;
/// Longest accepted wire form (a valid one has 162 bytes, the older form 151).
pub const MAX_LINE_BYTES: usize = 180;

/// Why the relay refuses a mesh key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No statement was sent (a client from before the binding).
    Required,
    /// The statement is malformed, does not verify for this mesh key, ends further ahead
    /// than allowed, or its device key is not an active device of the account (or not the
    /// device of the token).
    Invalid,
    /// The statement verifies but its end has passed (or it is of the older form after
    /// [`V1_UNTIL`]): the device signs a new one.
    Expired,
}

impl Refusal {
    /// The code clients act on.
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Required => "binding_required",
            Refusal::Invalid => "binding_invalid",
            Refusal::Expired => "binding_expired",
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
    /// Until when it holds (Unix seconds); `None`: the older form without an end.
    pub until: Option<u64>,
}

/// An end as written: decimal digits only, no sign, no leading zero.
fn parse_until(text: &str) -> Option<u64> {
    let plain = !text.is_empty()
        && text.len() <= 20
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
}

impl Binding {
    /// Parses the wire form `label ‖ ' ' ‖ device key ‖ ' ' ‖ until ‖ ' ' ‖ signature`, or the
    /// older `label ‖ ' ' ‖ device key ‖ ' ' ‖ signature` (base64url without padding; one
    /// trailing line feed is allowed, as in the binding file).
    pub fn parse(line: &str) -> Option<Self> {
        if line.len() > MAX_LINE_BYTES {
            return None;
        }
        let parts: Vec<&str> = line.strip_suffix('\n').unwrap_or(line).split(' ').collect();
        match parts.as_slice() {
            [label, device, until, proof] if *label == LABEL => Some(Self {
                device: identity::parse_public_key(device).ok()?,
                proof: identity::parse_signature(proof).ok()?,
                until: Some(parse_until(until)?),
            }),
            [label, device, proof] if *label == LABEL_V1 => Some(Self {
                device: identity::parse_public_key(device).ok()?,
                proof: identity::parse_signature(proof).ok()?,
                until: None,
            }),
            _ => None,
        }
    }

    /// What the device key signed: `label ‖ 0 ‖ device key ‖ mesh key ‖ until` (the older
    /// form without the end).
    pub fn message(&self, mesh_key: &[u8; MESH_KEY_BYTES]) -> Vec<u8> {
        let label = if self.until.is_some() {
            LABEL
        } else {
            LABEL_V1
        };
        let mut out = Vec::with_capacity(label.len() + 1 + PUBLIC_KEY_BYTES + MESH_KEY_BYTES + 8);
        out.extend_from_slice(label.as_bytes());
        out.push(0);
        out.extend_from_slice(&self.device);
        out.extend_from_slice(mesh_key);
        if let Some(until) = self.until {
            out.extend_from_slice(&until.to_be_bytes());
        }
        out
    }

    /// The last moment the statement counts: its end, or [`V1_UNTIL`] for the older form.
    pub fn ends(&self) -> u64 {
        self.until.unwrap_or(V1_UNTIL)
    }

    /// Verifies the signature for `mesh_key` (strict Ed25519: small-order keys and
    /// non-canonical signatures are refused).
    pub fn verify(&self, mesh_key: &[u8; MESH_KEY_BYTES]) -> Result<(), PopError> {
        let key = VerifyingKey::from_bytes(&self.device).map_err(|_| PopError::MalformedKey)?;
        if key.is_weak() {
            return Err(PopError::WeakKey);
        }
        key.verify_strict(&self.message(mesh_key), &Signature::from_bytes(&self.proof))
            .map_err(|_| PopError::BadSignature)
    }

    /// Whether the statement counts at `now`, by its time alone: `Expired` once its end has
    /// come, `Invalid` when the end lies further ahead than [`LIFETIME`] and [`SKEW`].
    pub fn current(&self, now: u64) -> Result<(), Refusal> {
        if now >= self.ends() {
            return Err(Refusal::Expired);
        }
        match self.until {
            Some(until) if until > now.saturating_add(LIFETIME + SKEW) => Err(Refusal::Invalid),
            _ => Ok(()),
        }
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
///
/// Also returns when the statement ends (Unix seconds): the relay ends the connection then.
/// `now` is the time it is checked at (Unix seconds).
pub fn vouching_device(
    conn: &Connection,
    caller: Caller,
    mesh_key_hex: &str,
    line: Option<&str>,
    now: u64,
) -> Result<(String, u64), Refusal> {
    let line = line.filter(|l| !l.is_empty()).ok_or(Refusal::Required)?;
    let binding = Binding::parse(line).ok_or(Refusal::Invalid)?;
    let mut mesh_key = [0u8; MESH_KEY_BYTES];
    hex::decode_to_slice(mesh_key_hex, &mut mesh_key).map_err(|_| Refusal::Invalid)?;
    binding.verify(&mesh_key).map_err(|_| Refusal::Invalid)?;
    binding.current(now)?;
    let device = devices::by_id(conn, &identity::device_id(&binding.device))
        .ok()
        .flatten()
        .ok_or(Refusal::Invalid)?;
    let vouches = device.account_id == caller.account_id
        && device.state == DeviceState::Active
        && device.public_key == Some(binding.device)
        && caller.device_row.is_none_or(|row| row == device.row);
    if vouches {
        Ok((device.device_id, binding.ends()))
    } else {
        Err(Refusal::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
    use ed25519_dalek::{Signer, SigningKey};

    /// The reference vectors of `ultar_cloud::identity::tests` and `ultar_mesh::binding::tests`:
    /// the signature of the device key with seed `[1; 32]` for the mesh key `[7; 32]` until
    /// 2027-01-01 00:00 UTC, and the older form without an end.
    const REFERENCE_UNTIL: u64 = 1_798_761_600;
    const REFERENCE_PROOF: &str = concat!(
        "18b936f89796258a1ba47ca4f34bc521c5e185a364046f8629d41858dfeb43d6",
        "dcf4a1ec8021adc3678cada13cc31563639dec24d288f8540c1c81adcf021701"
    );
    const REFERENCE_PROOF_V1: &str = concat!(
        "db4d138e55085f7ac4d207f45c991d90570e4c4fff265cf1016ece8c034aaacb",
        "bfcf52c8fb6833d5ddc00eee9378a019456cbda83a9ff1af6cd4bef47a026a0d"
    );
    /// Thirty days before the reference end.
    const NOW: u64 = REFERENCE_UNTIL - 30 * 24 * 60 * 60;

    fn signed(seed: u8, mesh_key: &[u8; 32], until: Option<u64>) -> Binding {
        let key = SigningKey::from_bytes(&[seed; 32]);
        let mut binding = Binding {
            device: key.verifying_key().to_bytes(),
            proof: [0; 64],
            until,
        };
        binding.proof = key.sign(&binding.message(mesh_key)).to_bytes();
        binding
    }

    fn line(b: &Binding) -> String {
        match b.until {
            Some(until) => format!(
                "{LABEL} {} {until} {}",
                B64.encode(b.device),
                B64.encode(b.proof)
            ),
            None => format!(
                "{LABEL_V1} {} {}",
                B64.encode(b.device),
                B64.encode(b.proof)
            ),
        }
    }

    #[test]
    fn the_reference_vector_verifies_and_the_layout_is_as_documented() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        assert_eq!(hex::encode(binding.proof), REFERENCE_PROOF);
        let message = binding.message(&[7; 32]);
        assert_eq!(message.len(), 20 + 1 + 32 + 32 + 8);
        assert_eq!(&message[..21], b"ultar-device-mesh-v2\0");
        assert_eq!(
            (&message[21..53], &message[53..85], &message[85..]),
            (
                &binding.device[..],
                &[7u8; 32][..],
                &REFERENCE_UNTIL.to_be_bytes()[..]
            )
        );
        assert_eq!(binding.verify(&[7; 32]), Ok(()));
        let v1 = signed(1, &[7; 32], None);
        assert_eq!(hex::encode(v1.proof), REFERENCE_PROOF_V1);
        assert_eq!(v1.verify(&[7; 32]), Ok(()));
    }

    #[test]
    fn a_statement_holds_for_its_two_keys_and_its_end_only() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        assert_eq!(binding.verify(&[8; 32]), Err(PopError::BadSignature));
        let stranger = Binding {
            device: signed(2, &[7; 32], None).device,
            ..binding.clone()
        };
        assert_eq!(stranger.verify(&[7; 32]), Err(PopError::BadSignature));
        let mut changed = binding.clone();
        changed.proof[10] ^= 1;
        assert_eq!(changed.verify(&[7; 32]), Err(PopError::BadSignature));
        let moved = Binding {
            until: Some(REFERENCE_UNTIL + 1),
            ..binding.clone()
        };
        assert_eq!(
            moved.verify(&[7; 32]),
            Err(PopError::BadSignature),
            "end moved"
        );
        let dropped = Binding {
            until: None,
            ..binding.clone()
        };
        assert_eq!(
            dropped.verify(&[7; 32]),
            Err(PopError::BadSignature),
            "end left out"
        );
        let weak = Binding {
            device: [0; 32],
            proof: [0; 64],
            until: Some(REFERENCE_UNTIL),
        };
        assert!(weak.verify(&[7; 32]).is_err(), "a weak device key");
    }

    #[test]
    fn a_statement_counts_until_its_end_and_not_beyond_ninety_days() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        assert_eq!(binding.current(NOW), Ok(()));
        assert_eq!(binding.current(REFERENCE_UNTIL - 1), Ok(()));
        assert_eq!(binding.current(REFERENCE_UNTIL), Err(Refusal::Expired));
        let edge = REFERENCE_UNTIL - LIFETIME - SKEW;
        assert_eq!(binding.current(edge), Ok(()));
        assert_eq!(
            binding.current(edge - 1),
            Err(Refusal::Invalid),
            "too far ahead"
        );
        // the older form: until 2027-03-21 00:00 UTC
        let v1 = signed(1, &[7; 32], None);
        assert_eq!(v1.current(V1_UNTIL - 1), Ok(()));
        assert_eq!(v1.current(V1_UNTIL), Err(Refusal::Expired));
        assert_eq!(Refusal::Expired.code(), "binding_expired");
    }

    #[test]
    fn the_wire_form_is_parsed_strictly() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        let good = line(&binding);
        assert_eq!(good.len(), 162);
        assert_eq!(Binding::parse(&good), Some(binding.clone()));
        assert_eq!(Binding::parse(&format!("{good}\n")), Some(binding));
        let v1 = signed(1, &[7; 32], None);
        assert_eq!(line(&v1).len(), 151);
        assert_eq!(Binding::parse(&line(&v1)), Some(v1));
        let weak = format!(
            "{LABEL} {} {REFERENCE_UNTIL} {}",
            B64.encode([0u8; 32]),
            B64.encode([0u8; 64])
        );
        for bad in [
            good[..good.len() - 9].to_owned(),
            good.replacen(LABEL, LABEL_V1, 1),
            good.replacen(LABEL, "ultar-device-mesh-v3", 1),
            good.replacen(&REFERENCE_UNTIL.to_string(), "01798761600", 1),
            good.replacen(&REFERENCE_UNTIL.to_string(), "-1", 1),
            good.replacen(&REFERENCE_UNTIL.to_string(), "1e9", 1),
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
