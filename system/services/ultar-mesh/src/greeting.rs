//! The first frame of a link: who this device is, what it can do, and whether it is paired with
//! the one it greets.
//!
//! The last tells a device that the person on the other one ended the pairing – also when it was
//! away then: it hears it with the next link. Its own side stays as it is, but it counts as refused
//! ([`crate::refusal`], "withdrawn"): nothing is offered to it or taken from it, and Settings says
//! why and offers to pair anew. Until 25.12.2026 it went on showing "connected" there (found with
//! two installed devices).

use crate::device::{self, Device};
use crate::node::{Effect, Node};
use crate::wire::{Frame, VERSION};

impl Node {
    /// What this device says of itself to `peer`.
    pub(crate) fn hello(&self, peer: &str) -> Frame {
        let link = self.links.get(peer);
        let caps = self.config.capabilities.iter();
        Frame::Hello {
            version: VERSION,
            name: device::clean_name(&self.config.name),
            kind: device::kind_word(self.config.kind).to_owned(),
            caps: caps
                .map(|c| device::capability_word(*c).to_owned())
                .collect(),
            apps: self.config.apps.clone(),
            paired: link.map(|link| self.trust.knows(peer, &link.key)),
        }
    }

    /// [`Node::hello`] for every linked device: something of it changed.
    pub(crate) fn greet_all(&self) -> Vec<Effect> {
        let peers = self.links.keys();
        peers
            .map(|peer| Effect::Send(peer.clone(), self.hello(peer)))
            .collect()
    }

    pub(crate) fn on_hello(&mut self, peer: &str, frame: Frame) -> Vec<Effect> {
        let Frame::Hello {
            name,
            kind,
            caps,
            apps,
            paired,
            ..
        } = frame
        else {
            return Vec::new();
        };
        let name = device::clean_name(&name);
        self.trust.seen(peer, &name, &kind);
        let mut ended = false;
        if let Some(link) = self.links.get_mut(peer) {
            link.device = Some(Device {
                id: peer.to_owned(),
                name,
                kind: device::kind_from(&kind),
                capabilities: device::capabilities_from(&caps),
                apps: apps.into_iter().take(512).collect(),
            });
            // a device before 25.12.2026 does not say it
            let parted = paired == Some(false);
            ended = parted && !link.parted;
            link.parted = parted;
        }
        let mut effects = Vec::new();
        if ended && self.trust.get(peer).is_some() {
            self.trust.over(peer);
            effects.extend(self.drop_offers(peer));
        }
        effects.push(Effect::Changed);
        effects
    }
}
