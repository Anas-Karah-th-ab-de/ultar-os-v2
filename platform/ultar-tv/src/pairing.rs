//! Pairing the box with the person's phone or computer. The mesh service makes a six-digit
//! code; the box shows it large and as a QR code that carries the same code with this
//! device's id ([`PairJoin::link`]). The other device reads the QR code with its camera – or
//! the person picks the box in Settings › Mesh and types the code – and asks there before it
//! pairs. The QR code says no more than the screen does; the code is good for a few minutes
//! and a few tries (the mesh's rule), then the box asks for a new one.

use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{MeshState, PairCode, PairJoin};

/// What the pairing page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// The code to read or type.
    Code {
        /// Six digits.
        code: String,
        /// What the QR code carries.
        link: String,
        /// This device's name in the mesh, as the other device lists it.
        name: String,
    },
    /// A device was paired while the page was open: its name.
    Paired(String),
    /// The mesh service does not answer or gave no code.
    Unavailable,
}

/// A pairing in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pairing {
    code: String,
    device: String,
    name: String,
    until: Instant,
    /// The devices that were paired when the page opened.
    before: Vec<String>,
    paired: Option<String>,
}

/// The ids of the paired devices of `state`.
fn paired(state: &MeshState) -> Vec<String> {
    let paired = state.peers.iter().filter(|p| p.paired);
    paired.map(|p| p.id.clone()).collect()
}

impl Pairing {
    /// A pairing with the code the mesh gave at `now`; `state` is the mesh as it is.
    pub fn new(state: &MeshState, code: PairCode, now: Instant) -> Pairing {
        Pairing {
            code: code.code,
            device: state.id.clone(),
            name: state.name.clone(),
            until: now + Duration::from_secs(u64::from(code.seconds)),
            before: paired(state),
            paired: None,
        }
    }

    /// Takes the mesh's newest state: a device paired since the page opened ends the pairing.
    pub fn update(&mut self, state: &MeshState) {
        let new = state
            .peers
            .iter()
            .find(|p| p.paired && !self.before.contains(&p.id));
        if let Some(peer) = new {
            self.paired = Some(peer.name.clone());
        }
    }

    /// Takes a new code (the old one ran out); the devices paired before stay the same.
    pub fn renew(&mut self, code: PairCode, now: Instant) {
        self.code = code.code;
        self.until = now + Duration::from_secs(u64::from(code.seconds));
    }

    /// The code ran out and nothing was paired: a new one is needed.
    pub fn expired(&self, now: Instant) -> bool {
        self.paired.is_none() && now >= self.until
    }

    /// What the page shows.
    pub fn page(&self) -> Page {
        if let Some(name) = &self.paired {
            return Page::Paired(name.clone());
        }
        let join = PairJoin {
            device: self.device.clone(),
            code: self.code.clone(),
        };
        Page::Code {
            code: self.code.clone(),
            link: join.link(),
            name: self.name.clone(),
        }
    }
}

/// The code as it is read aloud: two groups of three digits.
pub fn spaced(code: &str) -> String {
    match (code.get(..3), code.get(3..)) {
        (Some(a), Some(b)) if code.len() == 6 => format!("{a} {b}"),
        _ => code.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::mesh::{DeviceKind, Peer};

    fn peer(id: &str, name: &str, paired: bool) -> Peer {
        Peer {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Phone,
            capabilities: Vec::new(),
            paired,
            reachable: true,
            rights: Vec::new(),
        }
    }

    fn mesh(peers: Vec<Peer>) -> MeshState {
        MeshState {
            enabled: true,
            id: "abcdefghij234567klmn".into(),
            name: "Wohnzimmer".into(),
            peers,
        }
    }

    fn code(code: &str) -> PairCode {
        PairCode {
            code: code.into(),
            seconds: 300,
        }
    }

    #[test]
    fn the_page_shows_the_code_and_a_link_the_other_device_can_read() {
        let now = Instant::now();
        let p = Pairing::new(&mesh(Vec::new()), code("042917"), now);
        let Page::Code { code, link, name } = p.page() else {
            panic!("a code page");
        };
        assert_eq!((code.as_str(), name.as_str()), ("042917", "Wohnzimmer"));
        let join = PairJoin::from_link(&link).expect("a pairing link");
        assert_eq!(join.device, "abcdefghij234567klmn");
        assert_eq!(join.code, "042917");
        assert_eq!(spaced("042917"), "042 917");
        assert_eq!(spaced("12"), "12");
    }

    #[test]
    fn only_a_device_paired_since_the_page_opened_ends_the_pairing() {
        let now = Instant::now();
        let old = peer("oldoldoldoldoldoldol", "Laptop", true);
        let mut p = Pairing::new(&mesh(vec![old.clone()]), code("111111"), now);
        // seen but not paired, and the one paired before: the code stays
        let seen = peer("newnewnewnewnewnewne", "Handy", false);
        p.update(&mesh(vec![old.clone(), seen]));
        assert!(matches!(p.page(), Page::Code { .. }));
        // the code runs out: a new one, the same page
        assert!(!p.expired(now + Duration::from_secs(299)));
        assert!(p.expired(now + Duration::from_secs(300)));
        p.renew(code("222222"), now + Duration::from_secs(300));
        assert!(!p.expired(now + Duration::from_secs(301)));
        assert!(matches!(p.page(), Page::Code { code, .. } if code == "222222"));
        // the phone paired: done, and done stays done
        p.update(&mesh(vec![
            old,
            peer("newnewnewnewnewnewne", "Handy", true),
        ]));
        assert_eq!(p.page(), Page::Paired("Handy".into()));
        assert!(!p.expired(now + Duration::from_secs(10_000)));
    }
}
