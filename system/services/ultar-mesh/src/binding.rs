//! The mesh key bound to the device identity (`docs/archiv/DEVICE-IDENTITY.md` §4.1).
//!
//! The mesh has its own X25519 key; the Ed25519 device key lies with the account service.
//! That service signs `label ‖ 0 ‖ device key ‖ mesh key ‖ until` and puts the result into a
//! file this service only reads. The mesh sends it inside the encrypted channel, whose static
//! key is the mesh key the statement names – so a statement copied into another channel
//! does not verify there. The other device keeps the device key it saw first (at pairing,
//! or at the first link of an older pairing) and from then on accepts this device only
//! with a valid statement of exactly that key.
//!
//! A statement holds for 90 days from its signing (decision of the owner, 21.12.2026): a
//! checking side refuses one whose end has passed or lies further ahead than 90 days and one
//! day for clocks that differ. The older form without an end (`ultar-device-mesh-v1`) is
//! accepted until [`V1_UNTIL`] (2027-03-21 00:00 UTC) and then never again. A link whose
//! statement ends is closed ([`crate::runtime`]); a renewed statement is sent again.
//!
//! The layout mirrors `ultar_cloud::identity::mesh_binding_message`; a test signs with
//! that crate and checks here.

use crate::device;
use crate::node::{Effect, Node};
use crate::wire::Frame;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use ultar_bus::messages::mesh::RefusalReason;

/// Label that starts the signed statement (and the line of the binding file).
pub const LABEL: &str = "ultar-device-mesh-v2";
/// Label of the older statement without an end.
pub const LABEL_V1: &str = "ultar-device-mesh-v1";
/// How long a statement holds from its signing (90 days).
pub const LIFETIME: u64 = 90 * 24 * 60 * 60;
/// Allowance for clocks that differ: an end later than `now + LIFETIME + SKEW` is refused.
pub const SKEW: u64 = 24 * 60 * 60;
/// The last moment (Unix seconds, 2027-03-21 00:00 UTC) a statement without an end counts.
pub const V1_UNTIL: u64 = 1_805_587_200;
/// Length of a device key (Ed25519, public) in bytes.
pub const DEVICE_KEY_BYTES: usize = 32;
/// Length of a mesh key (X25519, public) in bytes.
pub const MESH_KEY_BYTES: usize = 32;
const PROOF_BYTES: usize = 64;
/// Largest binding or key file read (a valid binding has about 160 bytes).
const MAX_FILE_BYTES: u64 = 512;

/// A device key (Ed25519, public).
pub type DeviceKey = [u8; DEVICE_KEY_BYTES];

/// The time now, Unix seconds (0 when the clock is before 1970).
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// The device key's statement that a mesh key belongs to the same device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Binding {
    /// The device key.
    pub device: DeviceKey,
    /// Its signature over the statement.
    pub proof: [u8; PROOF_BYTES],
    /// Until when it holds (Unix seconds); `None`: the older form without an end.
    pub until: Option<u64>,
}

fn fixed<const N: usize>(bytes: Option<Vec<u8>>) -> Option<[u8; N]> {
    <[u8; N]>::try_from(bytes?.as_slice()).ok()
}

fn from_file<const N: usize>(text: &str) -> Option<[u8; N]> {
    fixed(URL_SAFE_NO_PAD.decode(text).ok())
}

/// An end as written: decimal digits only, no sign, no leading zero.
fn parse_until(text: &str) -> Option<u64> {
    let plain = !text.is_empty()
        && text.len() <= 20
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
}

fn read_small(file: &Path) -> Option<String> {
    let opened = std::fs::File::open(file).ok()?;
    let meta = opened.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut text = String::new();
    opened.take(MAX_FILE_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

impl Binding {
    /// What the device key signed for `mesh_key`.
    fn message(&self, mesh_key: &[u8]) -> Vec<u8> {
        let label = if self.until.is_some() {
            LABEL
        } else {
            LABEL_V1
        };
        let mut message =
            Vec::with_capacity(label.len() + 1 + DEVICE_KEY_BYTES + MESH_KEY_BYTES + 8);
        message.extend_from_slice(label.as_bytes());
        message.push(0);
        message.extend_from_slice(&self.device);
        message.extend_from_slice(mesh_key);
        if let Some(until) = self.until {
            message.extend_from_slice(&until.to_be_bytes());
        }
        message
    }

    /// The last moment the statement counts: its end, or [`V1_UNTIL`] for the older form.
    pub fn ends(&self) -> u64 {
        self.until.unwrap_or(V1_UNTIL)
    }

    /// `true` when the statement holds at `now`: its end has not come and (for the new form)
    /// lies no further ahead than [`LIFETIME`] and [`SKEW`].
    pub fn current(&self, now: u64) -> bool {
        let not_too_far = self
            .until
            .is_none_or(|until| until <= now.saturating_add(LIFETIME + SKEW));
        now < self.ends() && not_too_far
    }

    /// `true` when the statement is signed by its device key for exactly `mesh_key` and holds
    /// at `now`. Anything odd – a key of another length, a weak device key, a signature that
    /// is not canonical, an end that passed or lies too far ahead – is refused.
    pub fn valid_for(&self, mesh_key: &[u8], now: u64) -> bool {
        self.current(now) && self.signed_for(mesh_key)
    }

    /// `true` when the device key signed the statement for exactly `mesh_key` – whatever
    /// the time (the reason a refused one gives: ended, or not signed so).
    pub(crate) fn signed_for(&self, mesh_key: &[u8]) -> bool {
        if mesh_key.len() != MESH_KEY_BYTES {
            return false;
        }
        let Ok(key) = VerifyingKey::from_bytes(&self.device) else {
            return false;
        };
        !key.is_weak()
            && key
                .verify_strict(&self.message(mesh_key), &Signature::from_bytes(&self.proof))
                .is_ok()
    }

    /// The line of a binding file: `label device-key until signature`, or the older
    /// `label device-key signature` (keys base64url, no padding).
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.strip_suffix('\n').unwrap_or(text).split(' ').collect();
        match parts.as_slice() {
            [label, device, until, proof] if *label == LABEL => Some(Self {
                device: from_file(device)?,
                proof: from_file(proof)?,
                until: Some(parse_until(until)?),
            }),
            [label, device, proof] if *label == LABEL_V1 => Some(Self {
                device: from_file(device)?,
                proof: from_file(proof)?,
                until: None,
            }),
            _ => None,
        }
    }

    /// The line [`Binding::parse`] reads, without the line feed: what the relay is shown.
    pub fn line(&self) -> String {
        let (device, proof) = (
            URL_SAFE_NO_PAD.encode(self.device),
            URL_SAFE_NO_PAD.encode(self.proof),
        );
        match self.until {
            Some(until) => format!("{LABEL} {device} {until} {proof}"),
            None => format!("{LABEL_V1} {device} {proof}"),
        }
    }

    /// The binding in `file` when it is valid for `mesh_key` at `now` (`None`: no file, not
    /// a binding, one for another mesh key, or one that ended – then none is presented).
    pub fn read(file: &Path, mesh_key: &[u8], now: u64) -> Option<Self> {
        Self::parse(&read_small(file)?).filter(|b| b.valid_for(mesh_key, now))
    }

    /// The frame that presents the binding to a linked device.
    pub fn frame(&self) -> Frame {
        Frame::Bind {
            device: device::encode(&self.device),
            proof: device::encode(&self.proof),
            until: self.until,
        }
    }

    /// The device key a [`Frame::Bind`] proves for the channel whose other end has the
    /// static key `mesh_key`, at `now`, with the moment the proof ends.
    pub fn proven(
        device_key: &str,
        proof: &str,
        until: Option<u64>,
        mesh_key: &[u8],
        now: u64,
    ) -> Option<(DeviceKey, u64)> {
        let binding = Self {
            device: fixed(device::decode(device_key))?,
            proof: fixed(device::decode(proof))?,
            until,
        };
        binding
            .valid_for(mesh_key, now)
            .then_some((binding.device, binding.ends()))
    }
}

/// Label of the device key's statement about one channel (its handshake hash).
pub const CHANNEL_LABEL: &str = "ultar-device-mesh-channel-v1";

/// `true` when `proof` is `device`'s signature that it takes part in the channel with the
/// handshake hash `hash`: `label ‖ 0 ‖ device key ‖ hash` (the layout of
/// `ultar_cloud::identity::mesh_channel_message`). A copy of the mesh key and its binding on
/// another machine cannot make it: it needs the device key, which never leaves the account
/// service, and the hash is new for every channel.
pub fn channel_holds(device: &DeviceKey, hash: &[u8; 32], proof: &[u8]) -> bool {
    let Ok(proof) = <[u8; PROOF_BYTES]>::try_from(proof) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(device) else {
        return false;
    };
    let mut message = Vec::with_capacity(CHANNEL_LABEL.len() + 1 + DEVICE_KEY_BYTES + 32);
    message.extend_from_slice(CHANNEL_LABEL.as_bytes());
    message.push(0);
    message.extend_from_slice(device);
    message.extend_from_slice(hash);
    !key.is_weak()
        && key
            .verify_strict(&message, &Signature::from_bytes(&proof))
            .is_ok()
}

/// Writes this device's public mesh key to `file` for the account service (one line,
/// base64url; readable by everyone – it is public – and replaced as a whole).
pub fn publish_key(file: &Path, public: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_extension("new");
    let line = format!("{}\n", URL_SAFE_NO_PAD.encode(public));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(line.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, file));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

impl Node {
    /// Sets the binding this device presents (`None`: it has no device key). One that is
    /// not valid for this device's own mesh key now is not kept.
    pub fn set_binding(&mut self, binding: Option<Binding>) {
        let (key, now) = (self.key.clone(), self.trust.wall);
        self.trust.own = binding.filter(|b| b.valid_for(&key, now));
    }

    /// The binding this device presents now.
    pub fn binding(&self) -> Option<&Binding> {
        self.trust.own.as_ref()
    }

    /// The frame that presents this device's binding to `peer`.
    pub(crate) fn bind_frame(&self, peer: &str) -> Option<Effect> {
        let frame = self.trust.own.as_ref()?.frame();
        Some(Effect::Send(peer.to_owned(), frame))
    }

    /// This device's binding again to every linked device it is paired with – after it was
    /// renewed, so the others hold the link up to the new end.
    pub fn rebind(&self) -> Vec<Effect> {
        self.links
            .iter()
            .filter(|(peer, link)| self.trust.knows(peer, &link.key))
            .filter_map(|(peer, _)| self.bind_frame(peer))
            .collect()
    }

    /// Sets the time (Unix seconds) and returns the linked devices with a kept device key
    /// whose proven binding ended by then, or who presented one that does not hold: their
    /// links end (the caller closes the channels, as when a binding is withdrawn), so no
    /// direct channel stays up on an ended binding.
    pub fn set_time(&mut self, now: u64) -> Vec<String> {
        self.trust.wall = now;
        self.links
            .iter_mut()
            .filter(|(peer, _)| self.trust.pinned(peer))
            .filter_map(|(peer, link)| {
                if link.bound.is_some() && link.bound_until <= now {
                    link.refusal = Some((RefusalReason::Expired, link.bound_until));
                }
                link.refusal.map(|_| peer.clone())
            })
            .collect()
    }

    /// The runtime tells this channel's handshake hash. `Some`: this device presents a binding to
    /// `peer`, so it shows that the channel is its own as well – the host asks the account
    /// service to sign the hash ([`Effect::Prove`]).
    pub fn set_link_hash(&mut self, peer: &str, hash: [u8; 32]) -> Option<Effect> {
        let link = self.links.get_mut(peer)?;
        link.hash = Some(hash);
        let key = link.key.clone();
        (self.trust.own.is_some() && self.trust.knows(peer, &key)).then(|| Effect::Prove {
            peer: peer.to_owned(),
            hash,
        })
    }

    /// `true` when every channel of the paired device `peer` must be signed (it showed it does).
    pub fn wants_fresh(&self, peer: &str) -> bool {
        self.trust.wants_fresh(peer)
    }

    /// The frame with the signature of this channel to `peer`, when the channel is still the one
    /// the hash names (`None`: it went, or another came).
    pub fn fresh_frame(&self, peer: &str, hash: &[u8; 32], proof: &str) -> Option<Frame> {
        let link = self.links.get(peer)?;
        (link.hash.as_ref() == Some(hash) && !proof.is_empty()).then(|| Frame::Fresh {
            proof: proof.to_owned(),
        })
    }

    /// `peer` signed this channel: it counts when the device key it proved on this link signed
    /// exactly this channel's hash. From then on every channel of `peer` must be signed.
    pub(crate) fn on_fresh(&mut self, peer: &str, proof: &str) -> Vec<Effect> {
        let Some(link) = self.links.get_mut(peer) else {
            return Vec::new();
        };
        let proven = match (link.bound, link.hash, device::decode(proof)) {
            (Some(dev), Some(hash), Some(proof)) => channel_holds(&dev, &hash, &proof),
            _ => false,
        };
        link.fresh = proven;
        if proven {
            self.trust.want_fresh(peer);
        }
        vec![Effect::Changed]
    }

    /// `peer` presented a binding: it counts for this link only when it is valid for the
    /// static key of this very channel, now. A paired device without a kept device key gets
    /// this one kept; a kept one is never replaced here (only pairing anew does that).
    pub(crate) fn on_bind(
        &mut self,
        peer: &str,
        device_key: &str,
        proof: &str,
        until: Option<u64>,
    ) -> Vec<Effect> {
        let before = self.paired(peer);
        let now = self.trust.wall;
        let Some(link) = self.links.get_mut(peer) else {
            return Vec::new();
        };
        let proven = Binding::proven(device_key, proof, until, &link.key, now);
        link.bound = proven.map(|(device, _)| device);
        link.bound_until = proven.map_or(0, |(_, ends)| ends);
        link.refusal = match proven {
            Some(_) => None,
            None => Some(crate::refusal::why_not(
                device_key, proof, until, &link.key, now,
            )),
        };
        if let Some(device) = link.bound {
            let key = link.key.clone();
            if self.trust.knows(peer, &key) {
                self.trust.pin(peer, &device);
            }
        }
        self.note_refusal(peer);
        let mut effects = Vec::new();
        if before && !self.paired(peer) {
            // What ran for a paired device ends with the binding that carried it.
            effects.extend(self.drop_offers(peer));
            effects.extend(self.view_clear(peer));
            effects.extend(self.calls.peer_down(peer));
            effects.extend(self.calls.media.peer_down(peer));
        }
        effects.push(Effect::Changed);
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    /// 2027-01-01 00:00 UTC, the end of the reference vector.
    const REFERENCE_UNTIL: u64 = 1_798_761_600;
    /// A moment 30 days before it.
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

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The reference vectors of `ultar_cloud::identity::tests` and of the relay
    /// (`ultraos-server/src/mesh_binding.rs`): device key seed `[1; 32]`, mesh key `[7; 32]`
    /// (the new form until 2027-01-01 00:00 UTC, and the older form without an end).
    const REFERENCE_PROOF: &str = "18b936f89796258a1ba47ca4f34bc521c5e185a364046f8629d41858dfeb43d6\
                                   dcf4a1ec8021adc3678cada13cc31563639dec24d288f8540c1c81adcf021701";
    const REFERENCE_PROOF_V1: &str = "db4d138e55085f7ac4d207f45c991d90570e4c4fff265cf1016ece8c034aaacb\
                                      bfcf52c8fb6833d5ddc00eee9378a019456cbda83a9ff1af6cd4bef47a026a0d";

    #[test]
    fn a_binding_holds_for_its_mesh_key_only() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        assert_eq!(hex(&binding.proof), REFERENCE_PROOF);
        assert_eq!(hex(&signed(1, &[7; 32], None).proof), REFERENCE_PROOF_V1);
        assert!(binding.valid_for(&[7; 32], NOW));
        assert!(!binding.valid_for(&[8; 32], NOW), "another mesh key");
        assert!(!binding.valid_for(&[7; 31], NOW), "a cut mesh key");
        let stranger = Binding {
            device: signed(2, &[7; 32], None).device,
            ..binding.clone()
        };
        assert!(!stranger.valid_for(&[7; 32], NOW), "another device key");
        let mut changed = binding.clone();
        changed.proof[10] ^= 1;
        assert!(!changed.valid_for(&[7; 32], NOW), "a changed signature");
        let moved = Binding {
            until: Some(REFERENCE_UNTIL + 1),
            ..binding.clone()
        };
        assert!(!moved.valid_for(&[7; 32], NOW), "a changed end");
        let old_form = Binding {
            until: None,
            ..binding.clone()
        };
        assert!(!old_form.valid_for(&[7; 32], NOW), "the end left out");
        let weak = Binding {
            device: [0; 32],
            proof: [0; 64],
            until: Some(REFERENCE_UNTIL),
        };
        assert!(!weak.valid_for(&[7; 32], NOW), "a weak device key");
    }

    #[test]
    fn a_binding_holds_until_its_end_and_the_older_form_until_the_cut_off() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        assert!(binding.valid_for(&[7; 32], REFERENCE_UNTIL - 1));
        assert!(!binding.valid_for(&[7; 32], REFERENCE_UNTIL), "ended");
        assert!(!binding.valid_for(&[7; 32], REFERENCE_UNTIL + 100_000));
        // an end further ahead than 90 days and a day is refused (a device cannot vouch for years)
        let far_now = REFERENCE_UNTIL - LIFETIME - SKEW;
        assert!(binding.valid_for(&[7; 32], far_now));
        assert!(!binding.valid_for(&[7; 32], far_now - 1), "too far ahead");
        // the older form: until 2027-03-21 00:00 UTC, then never again
        let v1 = signed(1, &[7; 32], None);
        assert!(v1.valid_for(&[7; 32], V1_UNTIL - 1));
        assert!(!v1.valid_for(&[7; 32], V1_UNTIL));
        assert_eq!(v1.ends(), V1_UNTIL);
    }

    #[test]
    fn the_frame_carries_the_binding_and_refuses_what_is_cut_or_changed() {
        let binding = signed(1, &[7; 32], Some(REFERENCE_UNTIL));
        let Frame::Bind {
            device,
            proof,
            until,
        } = binding.frame()
        else {
            panic!("not a bind frame");
        };
        assert_eq!(until, Some(REFERENCE_UNTIL));
        assert_eq!(
            Binding::proven(&device, &proof, until, &[7; 32], NOW),
            Some((binding.device, REFERENCE_UNTIL))
        );
        assert_eq!(
            Binding::proven(&device, &proof, until, &[7; 32], REFERENCE_UNTIL),
            None,
            "ended"
        );
        assert_eq!(Binding::proven(&device, &proof, None, &[7; 32], NOW), None);
        assert_eq!(Binding::proven(&device, &proof, until, &[9; 32], NOW), None);
        assert_eq!(
            Binding::proven(&device, &proof[..proof.len() - 2], until, &[7; 32], NOW),
            None
        );
        assert_eq!(
            Binding::proven(&device[..20], &proof, until, &[7; 32], NOW),
            None
        );
        assert_eq!(Binding::proven(&device, "", until, &[7; 32], NOW), None);
        assert_eq!(Binding::proven("***", &proof, until, &[7; 32], NOW), None);
        let other = device::encode(&signed(2, &[7; 32], None).device);
        assert_eq!(Binding::proven(&other, &proof, until, &[7; 32], NOW), None);
    }

    #[test]
    fn a_channel_statement_holds_for_its_hash_and_key_only() {
        let key = SigningKey::from_bytes(&[1; 32]);
        let device = key.verifying_key().to_bytes();
        let mut message = b"ultar-device-mesh-channel-v1\0".to_vec();
        message.extend_from_slice(&device);
        message.extend_from_slice(&[0x33; 32]);
        let proof = key.sign(&message).to_bytes();
        assert!(channel_holds(&device, &[0x33; 32], &proof));
        assert!(
            !channel_holds(&device, &[0x34; 32], &proof),
            "another channel"
        );
        let other = SigningKey::from_bytes(&[2; 32]).verifying_key().to_bytes();
        assert!(
            !channel_holds(&other, &[0x33; 32], &proof),
            "another device key"
        );
        assert!(!channel_holds(&device, &[0x33; 32], &proof[..63]), "cut");
        assert!(!channel_holds(&[0; 32], &[0x33; 32], &[0; 64]), "weak key");
    }

    #[test]
    fn the_file_is_read_only_when_it_is_whole_and_for_this_mesh_key() {
        let dir = std::env::temp_dir().join(format!("mesh-binding-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mesh.binding");
        let binding = signed(3, &[7; 32], Some(REFERENCE_UNTIL));
        let line = format!("{}\n", binding.line());
        assert_eq!(Binding::read(&file, &[7; 32], NOW), None, "no file");
        std::fs::write(&file, &line).unwrap();
        assert_eq!(Binding::read(&file, &[7; 32], NOW), Some(binding));
        assert_eq!(
            Binding::read(&file, &[8; 32], NOW),
            None,
            "another mesh key"
        );
        assert_eq!(
            Binding::read(&file, &[7; 32], REFERENCE_UNTIL),
            None,
            "ended"
        );
        let v1 = signed(3, &[7; 32], None);
        std::fs::write(&file, format!("{}\n", v1.line())).unwrap();
        assert_eq!(Binding::read(&file, &[7; 32], NOW), Some(v1));
        assert_eq!(Binding::read(&file, &[7; 32], V1_UNTIL), None);
        for bad in [
            line[..line.len() - 9].to_owned(),
            line.replacen(LABEL, LABEL_V1, 1),
            line.replacen(LABEL, "ultar-device-mesh-v3", 1),
            line.replacen(&REFERENCE_UNTIL.to_string(), "01798761600", 1),
            format!("{} extra\n", line.trim_end()),
            "x".repeat(4000),
            String::new(),
        ] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(Binding::read(&file, &[7; 32], NOW), None);
        }
        assert_eq!(Binding::read(&dir, &[7; 32], NOW), None, "a folder");
        let out = dir.join("key.pub");
        publish_key(&out, &[7; 32]).unwrap();
        publish_key(&out, &[7; 32]).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert_eq!(from_file::<32>(text.trim_end()), Some([7u8; 32]));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
