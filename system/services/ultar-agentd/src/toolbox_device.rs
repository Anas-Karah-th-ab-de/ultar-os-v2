//! Which paired device a tool means (`continue_on`, `send_file`, `ask_device`): the person and
//! the model say its name, the mesh knows its id. This is settled before anybody is asked for
//! anything – the person had chosen a file in vain when the mesh did not know "Wohnzimmer" (two
//! devices in QEMU, 25.12.2026, OFFEN-PLAN 5.12) – and the system dialog names the device, not
//! its id. "Mein Handy" is the one phone that is paired, whatever its name.

use crate::msg;
use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::{Call, Outcome};
use ultar_bus::messages::mesh::{DeviceKind, MeshState, Peer};

/// The tools whose argument `device` is a paired device.
const DEVICE_TOOLS: [&str; 3] = ["continue_on", "send_file", "ask_device"];
const DEVICE: &str = "device";
/// What the model is told: no name of a device in it (those are data, the tool `devices` tells
/// them as such).
const UNKNOWN: &str = "no paired device has that name; the tool devices lists them";
const SEVERAL: &str = "several paired devices have that name; say the id the tool devices tells";
pub(crate) const AWAY: &str = "that device is not connected now";

/// A call as it runs (the device by its id) and as the person is asked about it (by its name).
pub(crate) struct Meant {
    pub(crate) call: Call,
    pub(crate) shown: Call,
}

/// The one paired and connected device `said` stands for: its id, its name in capitals or not, or
/// what people call its kind when there is one of it.
fn meant<'a>(state: &'a MeshState, said: &str) -> Result<&'a Peer, &'static str> {
    let one = |fits: &dyn Fn(&Peer) -> bool| {
        let mut found = state.peers.iter().filter(|p| p.paired && fits(p));
        match (found.next(), found.next()) {
            (Some(peer), None) => Ok(peer),
            (None, _) => Err(UNKNOWN),
            _ => Err(SEVERAL),
        }
    };
    let mut peer = one(&|p| p.id == said);
    if peer == Err(UNKNOWN) {
        peer = one(&|p| same_name(&p.name, said));
    }
    if let (Err(UNKNOWN), Some(kind)) = (peer, kind_of(said)) {
        peer = one(&|p| p.kind == kind);
    }
    peer.and_then(|p| if p.reachable { Ok(p) } else { Err(AWAY) })
}

/// The kind of device `said` is a word for and nothing else: "mein Handy", "the tablet".
fn kind_of(said: &str) -> Option<DeviceKind> {
    let said = said.to_lowercase();
    let mut words: Vec<&str> = said.split_whitespace().collect();
    if words.len() > 1 && msg::WHOSE.contains(&words[0]) {
        words.remove(0);
    }
    let said = words.join(" ");
    let named = msg::KINDS.iter().find(|(_, words)| words.contains(&&*said));
    named.map(|(kind, _)| *kind)
}

/// How the model is told what `peer` is, behind whether it is connected.
pub(crate) fn kind_told(peer: &Peer) -> &'static str {
    match peer.kind {
        DeviceKind::Phone => ", phone",
        DeviceKind::Tablet => ", tablet",
        DeviceKind::Desktop => ", computer",
        DeviceKind::Server => ", server",
        DeviceKind::Tv => ", TV",
        DeviceKind::Speaker => ", speaker",
        DeviceKind::Board | DeviceKind::Other => "",
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// How the person is told of `peer`: its name, with the id when another one is called the same.
fn shown(state: &MeshState, peer: &Peer) -> String {
    let others = state.peers.iter().filter(|p| p.paired && p.id != peer.id);
    if peer.name.trim().is_empty() || others.into_iter().any(|p| same_name(&p.name, &peer.name)) {
        format!("{} ({})", peer.name, peer.id)
    } else {
        peer.name.clone()
    }
}

impl BusTools<'_> {
    /// `call` with its device settled; `None`: a tool without one, or "the only one" (empty).
    /// `Err`: no such device, so nobody is asked and no window opens.
    pub(crate) fn meant_device(&self, call: &Call) -> Result<Option<Meant>, Outcome> {
        let said = call.arg(DEVICE).trim();
        if !DEVICE_TOOLS.contains(&call.tool.as_str()) || said.is_empty() {
            return Ok(None);
        }
        let state = self
            .client
            .subscribe::<MeshState>()
            .and_then(|s| s.recv_timeout(CALL_TIME));
        let Ok(state) = state else {
            return Err(done(false, "the mesh is not reachable"));
        };
        let peer = meant(&state, said).map_err(|why| done(false, why))?;
        let with = |device: String| {
            let mut call = call.clone();
            call.args.insert(DEVICE.to_owned(), device);
            call
        };
        Ok(Some(Meant {
            call: with(peer.id.clone()),
            shown: with(shown(&state, peer)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::mesh::DeviceKind;

    fn peer(id: &str, name: &str, paired: bool, reachable: bool) -> Peer {
        Peer {
            id: id.to_owned(),
            name: name.to_owned(),
            kind: DeviceKind::Desktop,
            capabilities: Vec::new(),
            paired,
            reachable,
            rights: Vec::new(),
        }
    }

    #[test]
    fn a_device_is_meant_by_its_name_or_its_id_and_only_a_paired_connected_one() {
        let state = MeshState {
            peers: vec![
                peer("a1", "Wohnzimmer", true, true),
                peer("b2", "Handy", true, false),
                peer("c3", "Tablet", true, true),
                peer("d4", "tablet", true, true),
                peer("e5", "Nachbar", false, true),
            ],
            ..MeshState::default()
        };
        let id = |said: &str| meant(&state, said).map(|p| p.id.as_str());
        assert_eq!(id("wohnzimmer"), Ok("a1"));
        assert_eq!(id(" Wohnzimmer "), Ok("a1"));
        assert_eq!(id("a1"), Ok("a1"));
        assert_eq!(id("handy"), Err(AWAY));
        assert_eq!(id("b2"), Err(AWAY));
        assert_eq!(id("Tablet"), Err(SEVERAL));
        assert_eq!(id("d4"), Ok("d4"));
        for unknown in ["Nachbar", "e5", "Küche", "Wohn", "mein Wohnzimmer"] {
            assert_eq!(id(unknown), Err(UNKNOWN), "{unknown}");
        }
        assert_eq!(shown(&state, &state.peers[0]), "Wohnzimmer");
        assert_eq!(shown(&state, &state.peers[3]), "tablet (d4)");
    }

    /// "Schick eine Datei an mein Handy": its name is "Pixel 9", and nobody says that.
    #[test]
    fn my_phone_is_the_one_phone_that_is_paired() {
        let of = |kind, mut peer: Peer| {
            peer.kind = kind;
            peer
        };
        let mut state = MeshState {
            peers: vec![
                peer("a1", "Arbeitsplatz", true, true),
                of(DeviceKind::Phone, peer("b2", "Pixel 9", true, true)),
                of(DeviceKind::Phone, peer("c3", "Nachbar", false, true)),
                of(DeviceKind::Tablet, peer("d4", "Handy", true, false)),
                of(DeviceKind::Tv, peer("e5", "Stube", true, false)),
            ],
            ..MeshState::default()
        };
        let id = |state: &MeshState, said: &str| meant(state, said).map(|p| p.id.clone());
        let phone = Ok("b2".to_owned());
        for said in ["Telefon", "mein Telefon", "My phone", "هاتفي", "الجوال"] {
            assert_eq!(id(&state, said), phone, "{said}");
        }
        assert_eq!(id(&state, "mein Rechner"), Ok("a1".to_owned()));
        // a name comes first; what is away or not there is said, never another one taken
        assert_eq!(id(&state, "Handy"), Err(AWAY));
        assert_eq!(id(&state, "mein Fernseher"), Err(AWAY));
        assert_eq!(id(&state, "das Telefon von Anna"), Err(UNKNOWN));
        assert_eq!(id(&state, "mein"), Err(UNKNOWN));
        state.peers[2].paired = true;
        assert_eq!(id(&state, "mein Telefon"), Err(SEVERAL));
        state.peers.truncate(1);
        assert_eq!(id(&state, "mein Telefon"), Err(UNKNOWN));
    }
}
