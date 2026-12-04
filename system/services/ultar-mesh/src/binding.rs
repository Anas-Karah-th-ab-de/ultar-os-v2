//! The mesh key bound to the device identity (`docs/DEVICE-IDENTITY.md` §4.1).
//!
//! The mesh has its own X25519 key; the Ed25519 device key lies with the account service.
//! That service signs `label ‖ 0 ‖ device key ‖ mesh key` and puts the result into a file
//! this service only reads. The mesh sends it inside the encrypted channel, whose static
//! key is the mesh key the statement names – so a statement copied into another channel
//! does not verify there. The other device keeps the device key it saw first (at pairing,
//! or at the first link of an older pairing) and from then on accepts this device only
//! with a valid statement of exactly that key.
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

/// Label that starts the signed statement (and the line of the binding file).
pub const LABEL: &str = "ultar-device-mesh-v1";
/// Length of a device key (Ed25519, public) in bytes.
pub const DEVICE_KEY_BYTES: usize = 32;
/// Length of a mesh key (X25519, public) in bytes.
pub const MESH_KEY_BYTES: usize = 32;
const PROOF_BYTES: usize = 64;
/// Largest binding or key file read (a valid binding has about 150 bytes).
const MAX_FILE_BYTES: u64 = 512;

/// A device key (Ed25519, public).
pub type DeviceKey = [u8; DEVICE_KEY_BYTES];

/// The device key's statement that a mesh key belongs to the same device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Binding {
    /// The device key.
    pub device: DeviceKey,
    /// Its signature over the statement.
    pub proof: [u8; PROOF_BYTES],
}

fn fixed<const N: usize>(bytes: Option<Vec<u8>>) -> Option<[u8; N]> {
    <[u8; N]>::try_from(bytes?.as_slice()).ok()
}

fn from_file<const N: usize>(text: &str) -> Option<[u8; N]> {
    fixed(URL_SAFE_NO_PAD.decode(text).ok())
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
    /// `true` when the statement is signed by its device key for exactly `mesh_key`.
    /// Anything odd – a key of another length, a weak device key, a signature that is not
    /// canonical – is refused.
    pub fn valid_for(&self, mesh_key: &[u8]) -> bool {
        if mesh_key.len() != MESH_KEY_BYTES {
            return false;
        }
        let Ok(key) = VerifyingKey::from_bytes(&self.device) else {
            return false;
        };
        let mut message = Vec::with_capacity(LABEL.len() + 1 + DEVICE_KEY_BYTES + MESH_KEY_BYTES);
        message.extend_from_slice(LABEL.as_bytes());
        message.push(0);
        message.extend_from_slice(&self.device);
        message.extend_from_slice(mesh_key);
        !key.is_weak()
            && key
                .verify_strict(&message, &Signature::from_bytes(&self.proof))
                .is_ok()
    }

    /// The line of a binding file: `label device-key signature` (base64url, no padding).
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_suffix('\n').unwrap_or(text).split(' ');
        let label = parts.next()?;
        let device = from_file(parts.next()?)?;
        let proof = from_file(parts.next()?)?;
        (label == LABEL && parts.next().is_none()).then_some(Self { device, proof })
    }

    /// The line [`Binding::parse`] reads, without the line feed: what the relay is shown.
    pub fn line(&self) -> String {
        let (device, proof) = (
            URL_SAFE_NO_PAD.encode(self.device),
            URL_SAFE_NO_PAD.encode(self.proof),
        );
        format!("{LABEL} {device} {proof}")
    }

    /// The binding in `file` when it is valid for `mesh_key` (`None`: no file, not a
    /// binding, or one for another mesh key – then none is presented).
    pub fn read(file: &Path, mesh_key: &[u8]) -> Option<Self> {
        Self::parse(&read_small(file)?).filter(|b| b.valid_for(mesh_key))
    }

    /// The frame that presents the binding to a linked device.
    pub fn frame(&self) -> Frame {
        Frame::Bind {
            device: device::encode(&self.device),
            proof: device::encode(&self.proof),
        }
    }

    /// The device key a [`Frame::Bind`] proves for the channel whose other end has the
    /// static key `mesh_key`.
    pub fn proven(device_key: &str, proof: &str, mesh_key: &[u8]) -> Option<DeviceKey> {
        let binding = Self {
            device: fixed(device::decode(device_key))?,
            proof: fixed(device::decode(proof))?,
        };
        binding.valid_for(mesh_key).then_some(binding.device)
    }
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
    /// not valid for this device's own mesh key is not kept.
    pub fn set_binding(&mut self, binding: Option<Binding>) {
        let key = self.key.clone();
        self.trust.own = binding.filter(|b| b.valid_for(&key));
    }

    /// The frame that presents this device's binding to `peer`.
    pub(crate) fn bind_frame(&self, peer: &str) -> Option<Effect> {
        let frame = self.trust.own.as_ref()?.frame();
        Some(Effect::Send(peer.to_owned(), frame))
    }

    /// `peer` presented a binding: it counts for this link only when it is valid for the
    /// static key of this very channel. A paired device without a kept device key gets
    /// this one kept; a kept one is never replaced here (only pairing anew does that).
    pub(crate) fn on_bind(&mut self, peer: &str, device_key: &str, proof: &str) -> Vec<Effect> {
        let before = self.paired(peer);
        let Some(link) = self.links.get_mut(peer) else {
            return Vec::new();
        };
        link.bound = Binding::proven(device_key, proof, &link.key);
        if let Some(device) = link.bound {
            let key = link.key.clone();
            if self.trust.knows(peer, &key) {
                self.trust.pin(peer, &device);
            }
        }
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

    /// The reference vector of `ultar_cloud::identity::tests` and of the relay
    /// (`ultraos-server/src/mesh_binding.rs`): device key seed `[1; 32]`, mesh key `[7; 32]`.
    const REFERENCE_PROOF: &str = "db4d138e55085f7ac4d207f45c991d90570e4c4fff265cf1016ece8c034aaacb\
                                   bfcf52c8fb6833d5ddc00eee9378a019456cbda83a9ff1af6cd4bef47a026a0d";

    #[test]
    fn a_binding_holds_for_its_mesh_key_only() {
        let binding = signed(1, &[7; 32]);
        let proof: String = binding.proof.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(proof, REFERENCE_PROOF);
        assert!(binding.valid_for(&[7; 32]));
        assert!(!binding.valid_for(&[8; 32]), "another mesh key");
        assert!(!binding.valid_for(&[7; 31]), "a cut mesh key");
        let stranger = Binding {
            device: signed(2, &[7; 32]).device,
            ..binding.clone()
        };
        assert!(!stranger.valid_for(&[7; 32]), "another device key");
        let mut changed = binding.clone();
        changed.proof[10] ^= 1;
        assert!(!changed.valid_for(&[7; 32]), "a changed signature");
        let weak = Binding {
            device: [0; 32],
            proof: [0; 64],
        };
        assert!(!weak.valid_for(&[7; 32]), "a weak device key");
    }

    #[test]
    fn the_frame_carries_the_binding_and_refuses_what_is_cut_or_changed() {
        let binding = signed(1, &[7; 32]);
        let Frame::Bind { device, proof } = binding.frame() else {
            panic!("not a bind frame");
        };
        assert_eq!(
            Binding::proven(&device, &proof, &[7; 32]),
            Some(binding.device)
        );
        assert_eq!(Binding::proven(&device, &proof, &[9; 32]), None);
        assert_eq!(
            Binding::proven(&device, &proof[..proof.len() - 2], &[7; 32]),
            None
        );
        assert_eq!(Binding::proven(&device[..20], &proof, &[7; 32]), None);
        assert_eq!(Binding::proven(&device, "", &[7; 32]), None);
        assert_eq!(Binding::proven("***", &proof, &[7; 32]), None);
        let other = device::encode(&signed(2, &[7; 32]).device);
        assert_eq!(Binding::proven(&other, &proof, &[7; 32]), None);
    }

    #[test]
    fn the_file_is_read_only_when_it_is_whole_and_for_this_mesh_key() {
        let dir = std::env::temp_dir().join(format!("mesh-binding-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mesh.binding");
        let binding = signed(3, &[7; 32]);
        let line = format!("{}\n", binding.line());
        assert_eq!(Binding::read(&file, &[7; 32]), None, "no file");
        std::fs::write(&file, &line).unwrap();
        assert_eq!(Binding::read(&file, &[7; 32]), Some(binding));
        assert_eq!(Binding::read(&file, &[8; 32]), None, "another mesh key");
        for bad in [
            line[..line.len() - 9].to_owned(),
            line.replacen(LABEL, "ultar-device-mesh-v2", 1),
            format!("{} extra\n", line.trim_end()),
            "x".repeat(4000),
            String::new(),
        ] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(Binding::read(&file, &[7; 32]), None);
        }
        assert_eq!(Binding::read(&dir, &[7; 32]), None, "a folder");
        let out = dir.join("key.pub");
        publish_key(&out, &[7; 32]).unwrap();
        publish_key(&out, &[7; 32]).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert_eq!(from_file::<32>(text.trim_end()), Some([7u8; 32]));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
