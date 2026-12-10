//! State of the page Settings › Mesh.

use ultar_bus::messages::mesh::{Grant, MeshState, PairCode, Peer};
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
    /// The folder for received files as a `files://` place, empty for the downloads
    /// (`None`: this device's mesh offers no choice).
    pub inbox: Option<String>,
    /// The ticket of the picker opened to choose that folder.
    pub inbox_pick: Option<String>,
}

impl MeshView {
    fn peers(&self, paired: bool) -> Vec<&Peer> {
        let peers = self.state.iter().flat_map(|s| s.peers.iter());
        peers
            .filter(|p| p.paired == paired && (paired || p.reachable))
            .collect()
    }

    /// The paired devices in the order shown.
    pub fn paired(&self) -> Vec<&Peer> {
        self.peers(true)
    }

    /// The devices in reach that are not paired.
    pub fn near(&self) -> Vec<&Peer> {
        self.peers(false)
    }

    /// The device whose page is open, while it is still paired.
    pub fn open(&self) -> Option<&Peer> {
        let id = self.device.as_deref()?;
        self.paired().into_iter().find(|p| p.id == id)
    }
}
