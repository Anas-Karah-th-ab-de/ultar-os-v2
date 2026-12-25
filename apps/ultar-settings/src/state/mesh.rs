//! State of the page Settings › Mesh.

use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{
    Grant, MeshState, PairCode, PairJoin, Peer, Refused, RelayState, RelayStatus,
};
use ultar_bus::Text;

/// The grants of a paired device in the order of the board *MeshDevice*.
pub const GRANTS: [Grant; 9] = [
    Grant::Handoff,
    Grant::Files,
    Grant::Clipboard,
    Grant::View,
    Grant::Control,
    Grant::Audio,
    Grant::Compute,
    Grant::Model,
    Grant::Call,
];

/// The channel to `peer` is end-to-end encrypted, as the mesh proves it: the service lists a
/// device as reachable only over a Noise XX channel in which both sides proved their key,
/// and as paired only when that key is the one kept at pairing (`ultar-mesh` `node.rs`
/// `state`). Anything else – not connected, not paired – shows no such label.
pub fn end_to_end(peer: &Peer) -> bool {
    peer.paired && peer.reachable
}

/// How long a pairing read from a QR code waits for its device: as long as a code is valid.
pub const OFFER_WAIT: Duration = Duration::from_secs(300);

/// What the page knows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeshView {
    /// The mesh (`None`: the service does not answer).
    pub state: Option<MeshState>,
    /// Why it does not.
    pub error: Option<Text>,
    /// The paired device whose page is open.
    pub device: Option<String>,
    /// The code this device shows.
    pub code: Option<PairCode>,
    /// The nearby device whose code is being typed.
    pub join: Option<String>,
    /// A pairing the camera read from a QR code (`settings://mesh/pair?…`) and since when it
    /// waits for its device to come in reach. Nothing is paired by it: it opens the dialog.
    pub offer: Option<(PairJoin, Instant)>,
    /// The code of the open join dialog when it came from a QR code (the field starts with it).
    pub scanned: Option<String>,
    /// The folder for received files as a `files://` place, empty for the downloads
    /// (`None`: this device's mesh offers no choice).
    pub inbox: Option<String>,
    /// The ticket of the picker opened to choose that folder.
    pub inbox_pick: Option<String>,
    /// The relay and the refused devices (`mesh.relay`; `None`: the mesh says nothing).
    pub relay: Option<RelayStatus>,
}

impl MeshView {
    fn peers(&self, paired: bool) -> Vec<&Peer> {
        let peers = self.state.iter().flat_map(|s| s.peers.iter());
        peers
            .filter(|p| p.paired == paired && (paired || p.reachable))
            .collect()
    }

    /// The paired devices in the order shown (a refused one shows apart, with the reason).
    pub fn paired(&self) -> Vec<&Peer> {
        let mut paired = self.peers(true);
        paired.retain(|p| !self.is_refused(p));
        paired
    }

    /// The devices the mesh refused, in the order of `mesh.state`, each with its place in
    /// [`MeshView::near`] when it is in reach (`None`: out of reach, kept with its reason).
    pub fn refused(&self) -> Vec<(&Peer, &Refused, Option<usize>)> {
        let near = self.near();
        let peers = self.state.iter().flat_map(|s| s.peers.iter());
        peers
            .filter_map(|p| {
                let why = self.refusal(&p.id)?;
                let place = near.iter().position(|n| n.id == p.id);
                (p.paired || place.is_some()).then_some((p, why, place))
            })
            .collect()
    }

    /// Why the mesh refused the device `id` (`None`: it did not).
    pub fn refusal(&self, id: &str) -> Option<&Refused> {
        let relay = self.relay.as_ref()?;
        relay.refused.iter().find(|r| r.device == id)
    }

    /// Whether the paired device `id` is reached through the relay right now.
    pub fn is_relayed(&self, id: &str) -> bool {
        self.relay
            .as_ref()
            .is_some_and(|r| r.relayed.iter().any(|d| d == id))
    }

    /// The devices in reach that are not paired (the refused ones among them: see
    /// [`MeshView::refused`]).
    pub fn near(&self) -> Vec<&Peer> {
        self.peers(false)
    }

    /// Whether the mesh refused `peer`: paired once, but its device key does not
    /// prove the pairing any more (OFFEN-PLAN 6.3c). Shown with the reason, not as "not paired".
    pub fn is_refused(&self, peer: &Peer) -> bool {
        self.refusal(&peer.id).is_some()
    }

    /// The relay as it is shown: `None` when this device uses none (or the mesh is off).
    pub fn relay_state(&self) -> Option<RelayState> {
        self.relay
            .as_ref()
            .map(|r| r.relay)
            .filter(|s| *s != RelayState::None)
    }

    /// The device the question "Unpair?" is about: the one whose page is open, or a refused one.
    pub fn leaving(&self) -> Option<&Peer> {
        let id = self.device.as_deref()?;
        let peers = self.state.iter().flat_map(|s| s.peers.iter());
        peers.into_iter().find(|p| p.id == id)
    }

    /// The device whose page is open, while it is still paired.
    pub fn open(&self) -> Option<&Peer> {
        let id = self.device.as_deref()?;
        self.paired().into_iter().find(|p| p.id == id)
    }
}
