//! Networks that ask for a sign-in (802.1X): the packets of a server and the helper that answers
//! them are played here (the protocol itself: `ultar-eap`, `tools/eap-e2e`); what is tested is that
//! this service carries them, takes the key, and joins nothing else under the same name.

use super::fakes::*;
use super::*;
use crate::sign_in::{frame_of, Helper, START_FRAME};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::eap::{MasterKey, Said};
use ultar_bus::messages::net::SignInProblem;
use ultar_netproto::wpa::eapol::info;
use ultar_netproto::wpa::KeyMgmt;

const BSSID: [u8; 6] = [2, 0, 0, 0, 0, 1];

/// The server behind the access point: asks for the name, then for the password.
#[derive(Default)]
pub struct Server {
    /// The key both sides have after a sign-in; the next one is another.
    pub key: u8,
    /// `START` frames heard.
    pub starts: usize,
    pub right: &'static str,
    /// Passwords that came.
    pub asked: usize,
    id: u8,
}

impl Server {
    fn checks(&mut self, said: &[u8]) -> bool {
        self.asked += 1;
        said == self.right.as_bytes()
    }
}

impl Air {
    fn server_says(&mut self, code: u8, kind: &[u8]) {
        self.server.id += 1;
        let p = [&[code, self.server.id, 0, 4 + kind.len() as u8], kind].concat();
        self.events.push_back(WifiEvent::Eapol {
            ifindex: 3,
            from: BSSID,
            frame: frame_of(&p),
        });
    }

    /// An EAPOL frame of the device that is no key frame.
    pub fn server_answer(&mut self, to: [u8; 6], frame: &[u8]) {
        assert_eq!(to, BSSID);
        if frame == START_FRAME {
            self.server.starts += 1;
            return self.server_says(1, &[1]);
        }
        match (frame[8], &frame[9..]) {
            (1, name) => {
                assert_eq!(name, b"anonymous");
                self.server_says(1, &[25, 0x20]);
            }
            (25, said) if self.server.checks(said) => {
                self.server.key += 1;
                self.aps[0].pmk = Some([self.server.key; 32]);
                self.server_says(3, &[]);
                self.begin_handshake();
            }
            _ => self.server_says(4, &[]),
        }
    }

    fn begin_handshake(&mut self) {
        let ap = &mut self.aps[0];
        ap.replay += 1;
        let bits = info::ACK | info::PAIRWISE;
        let nonce = [0x40 + self.server.key; 32];
        self.anonce = Some(nonce);
        self.done = false;
        let m1 = frame_of_key(ap.eap.unwrap(), bits, ap.replay, nonce);
        self.events.push_back(WifiEvent::Eapol {
            ifindex: 3,
            from: BSSID,
            frame: m1,
        });
    }
}

fn frame_of_key(mgmt: KeyMgmt, bits: u16, replay: u64, nonce: [u8; 32]) -> Vec<u8> {
    super::fakes::frame_of(mgmt, bits, replay, nonce, vec![]).to_bytes()
}

/// What `ultar-eapd` does, without the cryptography.
#[derive(Default)]
struct Player {
    password: String,
    sessions: u32,
    keys: u8,
}

impl Helper for Player {
    fn begin(&mut self, s: &SignIn) -> Result<u32, SignInProblem> {
        if s.domain.is_none() {
            return Err(SignInProblem::Incomplete);
        }
        self.password = s.password.as_ref().unwrap().expose().to_owned();
        self.sessions += 1;
        Ok(self.sessions)
    }

    fn packet(&mut self, session: u32, p: Vec<u8>) -> Said {
        assert_eq!(session, self.sessions);
        let answer = |kind: u8, data: &[u8]| {
            let mut a = vec![2, p[1], 0, 5 + data.len() as u8, kind];
            a.extend_from_slice(data);
            Said {
                answer: Some(a),
                ..Said::default()
            }
        };
        match (p[0], p.get(4)) {
            (1, Some(1)) => answer(1, b"anonymous"),
            (1, Some(25)) => answer(25, self.password.as_bytes()),
            (3, _) => {
                self.keys += 1;
                Said {
                    key: Some(MasterKey([self.keys; 32])),
                    ..Said::default()
                }
            }
            _ => Said {
                problem: Some(SignInProblem::Refused),
                ..Said::default()
            },
        }
    }

    fn end(&mut self, _: u32) {}
}

/// An RSN element with the key management suites `akms`.
fn rsn(akms: &[u8], caps: u8) -> Vec<u8> {
    let mut e = vec![48, 0, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4];
    e.extend_from_slice(&[akms.len() as u8, 0]);
    for a in akms {
        e.extend_from_slice(&[0, 0x0f, 0xac, *a]);
    }
    e.extend_from_slice(&[caps, 0]);
    e[1] = e.len() as u8 - 2;
    e
}

fn rig(tag: &str, akms: &[u8], caps: u8, mgmt: KeyMgmt) -> Rig {
    let dir = std::env::temp_dir().join(format!("netd-eap-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut office = ap(1, b"office", -5000, None, Some(rsn(akms, caps)));
    office.eap = Some(mgmt);
    let mut air = Air {
        aps: vec![office],
        ..Air::default()
    };
    air.server.right = "geheim";
    with_player(Rig::open(dir, Arc::new(Mutex::new(air))))
}

fn with_player(mut r: Rig) -> Rig {
    r.core.at_network.helper = Box::new(Player::default());
    r
}

fn sign_in(password: &str) -> SignIn {
    SignIn {
        identity: "mona".into(),
        password: Some(Secret::new(password.into())),
        domain: Some("firma.example".into()),
        ..SignIn::default()
    }
}

fn join(r: &mut Rig, s: SignIn) -> SignInAnswer {
    let (tx, rx) = channel();
    let reply = Box::new(move |a| tx.send(a).unwrap());
    let c = super::super::sign_in::command(b"office".to_vec(), s, true, reply);
    r.core.command(c, r.now);
    r.wait(&rx)
}

#[test]
fn a_network_with_a_sign_in_is_joined_and_kept() {
    for (tag, akms, caps, mgmt) in [
        ("alt", &[1u8, 5][..], 0x80, KeyMgmt::Eap),
        ("neu", &[5], 0xc0, KeyMgmt::EapSha256),
    ] {
        let mut r = rig(tag, akms, caps, mgmt);
        assert_eq!(
            join(&mut r, sign_in("geheim")),
            (JoinOutcome::Connected, None)
        );
        {
            let air = r.air.lock().unwrap();
            assert_eq!(air.server.starts, 1, "the access point had to be asked");
            assert!(air.done, "the handshake with the key of the sign-in");
            assert_eq!(air.authorized, vec![BSSID]);
            let asked = air.rsn_sent[0].clone();
            assert_eq!(asked, air.rsn_sent[1], "the same element in message 2");
            let info = ultar_netproto::wpa::rsn::RsnInfo::parse(&asked).unwrap();
            assert_eq!(info.enterprise(), Some(mgmt));
        }
        // kept with its sign-in: joined again without being asked, the password only in its file
        let (dir, air) = (r.dir.clone(), r.air.clone());
        let list = std::fs::read(dir.join("wifi")).unwrap();
        assert!(!list.windows(6).any(|w| w == b"geheim"));
        let mut again = with_player(Rig::open(dir, air));
        again.air.lock().unwrap().server.key = 0;
        again.run(8_000);
        assert_eq!(again.core.status().ssid.as_deref(), Some("office"));
        assert_eq!(again.air.lock().unwrap().server.key, 1);
        std::mem::forget(r);
    }
}

#[test]
fn what_a_sign_in_stopped_at_is_said() {
    let mut r = rig("nein", &[1], 0, KeyMgmt::Eap);
    let refused = (JoinOutcome::WrongPassword, Some(SignInProblem::Refused));
    assert_eq!(join(&mut r, sign_in("falsch")), refused);
    let mut none = sign_in("geheim");
    none.domain = None;
    let incomplete = (JoinOutcome::PasswordNeeded, Some(SignInProblem::Incomplete));
    assert_eq!(join(&mut r, none), incomplete);
    assert!(r.core.saved.is_empty(), "nothing is kept of a failed one");
    // a password alone is not enough, and asking without anything says so
    assert_eq!(
        r.join("office", Some("geheim-lang"), true),
        JoinOutcome::PasswordNeeded
    );
    r.core.at_network.helper = Box::new(crate::sign_in::Nobody);
    let nobody = (JoinOutcome::Failed, Some(SignInProblem::NoService));
    assert_eq!(join(&mut r, sign_in("geheim")), nobody);
}

/// The password was changed at the server: a device that goes on trying the old one every few seconds
/// locks the person's account.
#[test]
fn a_refused_sign_in_is_not_repeated_until_the_account_is_locked() {
    let mut r = rig("ruht", &[1], 0, KeyMgmt::Eap);
    assert_eq!(join(&mut r, sign_in("geheim")).0, JoinOutcome::Connected);
    {
        let mut air = r.air.lock().unwrap();
        (air.server.right, air.server.asked, air.station_gone) = ("neu", 0, true);
    }
    r.run(15 * 60_000);
    let asked = r.air.lock().unwrap().server.asked;
    assert!(
        (2..=3).contains(&asked),
        "{asked} wrong passwords in a quarter of an hour"
    );
    // asked for by the person: at once; with the new password it is kept and comes back by itself
    assert_eq!(join(&mut r, sign_in("neu")).0, JoinOutcome::Connected);
    r.air.lock().unwrap().station_gone = true;
    r.run(30_000);
    assert_eq!(r.core.status().ssid.as_deref(), Some("office"));
}

/// Somebody else's access point of the same name, open or with a password: never joined.
#[test]
fn no_other_network_of_the_name_is_taken() {
    let mut r = rig("doppel", &[1], 0, KeyMgmt::Eap);
    assert_eq!(join(&mut r, sign_in("geheim")).0, JoinOutcome::Connected);
    {
        let mut air = r.air.lock().unwrap();
        air.aps = vec![
            ap(8, b"office", -3000, None, None),
            ap(9, b"office", -3000, Some("whatever-pass"), Some(rsn_psk())),
        ];
        air.connects = 0;
        air.station_gone = true;
    }
    r.run(60_000);
    assert_eq!(r.air.lock().unwrap().connects, 0);
    assert_eq!(join(&mut r, sign_in("geheim")).0, JoinOutcome::NotFound);
}

#[test]
fn only_what_this_release_speaks() {
    let mut r = rig("suite-b", &[12], 0xc0, KeyMgmt::Eap);
    assert_eq!(join(&mut r, sign_in("geheim")).0, JoinOutcome::Unsupported);
}

/// The server asks again while the device is connected: a new key without a break.
#[test]
fn the_server_asks_again() {
    let mut r = rig("wieder", &[1], 0, KeyMgmt::Eap);
    assert_eq!(join(&mut r, sign_in("geheim")).0, JoinOutcome::Connected);
    let before = r.air.lock().unwrap().keys.clone();
    r.air.lock().unwrap().server_says(1, &[1]);
    r.run(500);
    let air = r.air.lock().unwrap();
    assert!(air.done && air.server.key == 2, "a second handshake");
    assert!(air.keys.len() > before.len());
    assert_ne!(
        air.keys[before.len()].2,
        before[0].2,
        "another pairwise key"
    );
    assert_eq!(air.disconnects, 0);
}
