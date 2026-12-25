//! The device key signs each channel of the mesh (`docs/OFFEN-PLAN.md` 6.3b): a copy of the
//! mesh key and its binding ([`crate::binding`]) on another machine cannot, because the
//! device key never leaves the account service. Once a device showed that it signs its
//! channels, an unsigned one of it is refused – so this device's own signature is asked for
//! until it went out.

use crate::binding::{DeviceKey, DEVICE_KEY_BYTES, PROOF_BYTES};
use crate::device;
use crate::node::{Effect, Link, Node};
use crate::wire::Frame;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use std::time::{Duration, Instant};

/// Longest wait for the account service's signature of a channel; then it is asked again.
pub const SIGN_AGAIN: Duration = Duration::from_secs(6);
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

/// A signature as text. The account service writes base64url (`account.mesh_proof`), the frames of
/// the mesh the standard alphabet. A device before 25.12.2026 sent the account service's text on as
/// it was and read every one in the other alphabet: 14 of 15 signatures were refused.
fn signature(text: &str) -> Option<[u8; PROOF_BYTES]> {
    let bytes = device::decode(text).or_else(|| URL_SAFE_NO_PAD.decode(text).ok())?;
    bytes.try_into().ok()
}

/// Whether this device signed a channel it presented its binding on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OwnSign {
    /// Not yet: the account service was asked, or is asked when a tick finds it.
    #[default]
    Owed,
    /// Not yet, and it is asked again then.
    Again(Instant),
    /// The signature went out on this channel.
    Sent,
}

impl Node {
    /// The runtime tells this channel's handshake hash. `Some`: this device presents a binding to
    /// `peer`, so it shows that the channel is its own as well – the host asks the account
    /// service to sign the hash ([`Effect::Prove`]).
    pub fn set_link_hash(&mut self, peer: &str, hash: [u8; 32]) -> Option<Effect> {
        let link = self.links.get_mut(peer)?;
        link.hash = Some(hash);
        link.own_sign = OwnSign::Owed;
        let key = link.key.clone();
        (self.trust.own.is_some() && self.trust.knows(peer, &key)).then(|| Effect::Prove {
            peer: peer.to_owned(),
            hash,
        })
    }

    /// The channels this device presented its binding on and has not signed yet, to be asked
    /// for once more: a paired device that keeps channels signed refuses an unsigned one, so
    /// an account service that was busy or just starting must not leave it refused until the
    /// channel ends for another reason.
    pub(crate) fn sign_again(&mut self, now: Instant) -> Vec<Effect> {
        if self.trust.own.is_none() {
            return Vec::new();
        }
        let trust = &self.trust;
        let mut effects = Vec::new();
        let paired = |(peer, link): &(&String, &mut Link)| trust.knows(peer, &link.key);
        for (peer, link) in self.links.iter_mut().filter(paired) {
            let Some(hash) = link.hash else {
                continue;
            };
            let due = match link.own_sign {
                OwnSign::Sent => continue,
                OwnSign::Owed => false,
                OwnSign::Again(at) => now >= at,
            };
            if due {
                let peer = peer.clone();
                effects.push(Effect::Prove { peer, hash });
            }
            if due || link.own_sign == OwnSign::Owed {
                link.own_sign = OwnSign::Again(now + SIGN_AGAIN);
            }
        }
        effects
    }

    /// `true` when every channel of the paired device `peer` must be signed (it showed it does).
    pub fn wants_fresh(&self, peer: &str) -> bool {
        self.trust.wants_fresh(peer)
    }

    /// The frame with the signature of this channel to `peer`, when `proof` (the account
    /// service's answer) is one and the channel is still the one the hash names (`None`: it went,
    /// or another came); from then on the channel is signed.
    pub fn fresh_frame(&mut self, peer: &str, hash: &[u8; 32], proof: &str) -> Option<Frame> {
        let link = self.links.get_mut(peer)?;
        let proof = signature(proof).filter(|_| link.hash.as_ref() == Some(hash))?;
        link.own_sign = OwnSign::Sent;
        let proof = device::encode(&proof);
        Some(Frame::Fresh { proof })
    }

    /// `peer` signed this channel: it counts when the device key it proved on this link signed
    /// exactly this channel's hash. From then on every channel of `peer` must be signed.
    pub(crate) fn on_fresh(&mut self, peer: &str, proof: &str) -> Vec<Effect> {
        let Some(link) = self.links.get_mut(peer) else {
            return Vec::new();
        };
        let proven = match (link.bound, link.hash, signature(proof)) {
            (Some(dev), Some(hash), Some(proof)) => channel_holds(&dev, &hash, &proof),
            _ => false,
        };
        link.fresh = proven;
        if proven {
            self.trust.want_fresh(peer);
        }
        vec![Effect::Changed]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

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
}
