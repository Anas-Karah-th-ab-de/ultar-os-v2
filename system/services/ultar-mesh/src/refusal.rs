//! Why a paired device is refused, and over which way linked devices are reached
//! (`mesh.relay`, `docs/OFFEN-PLAN.md` 6.3c).
//!
//! A paired device with a kept device key is accepted only with a valid binding of exactly
//! that key ([`crate::binding`]). When it is not, the mesh says why: the binding ended, none is
//! presented any more or the person there ended the pairing (withdrawn, [`crate::greeting`]),
//! another device key is proved, or the binding does not verify. The reason is kept after the link ended, so Settings keeps showing it, until the
//! device proves its binding again, is paired anew or unpaired. Nothing here makes the check
//! weaker: it only names the outcome.

use crate::binding::Binding;
use crate::device;
use crate::node::{Link, Node};
use ultar_bus::messages::mesh::{RefusalReason, Refused};

const DAY: u64 = 24 * 60 * 60;

/// Why a presented binding that does not hold for `mesh_key` at `now` fails, with the end it
/// names: signed for this key but ended → [`RefusalReason::Expired`]; anything else (cannot be
/// read, not signed for this key, an end too far ahead) → [`RefusalReason::Signature`].
pub(crate) fn why_not(
    device_key: &str,
    proof: &str,
    until: Option<u64>,
    mesh_key: &[u8],
    now: u64,
) -> (RefusalReason, u64) {
    let parsed = (|| {
        let device = <[u8; 32]>::try_from(device::decode(device_key)?.as_slice()).ok()?;
        let proof = <[u8; 64]>::try_from(device::decode(proof)?.as_slice()).ok()?;
        Some(Binding {
            device,
            proof,
            until,
        })
    })();
    match parsed {
        Some(b) if b.signed_for(mesh_key) && b.ends() <= now => (RefusalReason::Expired, b.ends()),
        _ => (RefusalReason::Signature, 0),
    }
}

impl Node {
    /// Why the linked device `id` is refused now (`None`: accepted, or not paired with this
    /// channel key).
    fn refusal_of(&self, id: &str, link: &Link) -> Option<(RefusalReason, u64)> {
        if !self.trust.knows(id, &link.key) {
            return None;
        }
        if link.parted {
            return Some((RefusalReason::Withdrawn, 0));
        }
        if let Some(why) = link.refusal.filter(|_| self.trust.pinned(id)) {
            return Some(why);
        }
        if self.trust.accepts(id, &link.key, self.proof_of(link)) {
            return None;
        }
        Some(match link.bound {
            Some(_) if link.bound_until <= self.trust.wall => {
                (RefusalReason::Expired, link.bound_until)
            }
            Some(_) => (RefusalReason::OtherDevice, 0),
            None => (RefusalReason::Withdrawn, 0),
        })
    }

    /// Keeps (or forgets) why the linked device `peer` is refused – called when it presented
    /// a binding and before its link ends.
    pub(crate) fn note_refusal(&mut self, peer: &str) {
        let why = self.links.get(peer).map(|link| self.refusal_of(peer, link));
        match why {
            Some(Some(why)) => {
                self.trust.refused.insert(peer.to_owned(), why);
            }
            Some(None) if self.paired(peer) => {
                self.trust.refused.remove(peer);
            }
            _ => {}
        }
    }

    /// The paired devices that are refused, with the reason: those linked now as they stand,
    /// and those whose link ended refused as they were then.
    pub fn refused_peers(&self) -> Vec<Refused> {
        let now = self.trust.wall;
        let mut out: Vec<Refused> = Vec::new();
        let mut add = |device: &str, (reason, ended): (RefusalReason, u64)| {
            let days = if reason == RefusalReason::Expired {
                u32::try_from(now.saturating_sub(ended) / DAY).unwrap_or(u32::MAX)
            } else {
                0
            };
            out.push(Refused {
                device: device.to_owned(),
                reason,
                days,
            });
        };
        for (id, link) in &self.links {
            if let Some(why) = self.refusal_of(id, link) {
                add(id, why);
            }
        }
        for (id, why) in &self.trust.refused {
            if !self.links.contains_key(id) && self.trust.get(id).is_some() {
                add(id, *why);
            }
        }
        out
    }

    /// Marks whether the link to `peer` runs through the relay.
    pub fn set_route(&mut self, peer: &str, relayed: bool) {
        if let Some(link) = self.links.get_mut(peer) {
            link.relayed = relayed;
        }
    }

    /// The paired devices linked right now through the relay.
    pub fn relayed_peers(&self) -> Vec<String> {
        self.links
            .iter()
            .filter(|(id, link)| link.relayed && self.paired(id))
            .map(|(id, _)| id.clone())
            .collect()
    }
}
