//! Against the recorded handshakes of `tests/vectors` (made by an independent reference, see
//! `gen_handshake.py` and `gen_handshake_sae.py`), and against this crate's own supplicant.

use super::*;
use crate::wpa::handshake::Step;
use crate::wpa::Supplicant;

fn vector(sae: bool, name: &str) -> Vec<u8> {
    let text = match sae {
        true => include_str!("../../tests/vectors/handshake_sae.txt"),
        false => include_str!("../../tests/vectors/handshake.txt"),
    };
    let line = text
        .lines()
        .find(|l| l.split(' ').next() == Some(name))
        .unwrap();
    let hex = line.split(' ').nth(1).unwrap();
    let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(byte).collect()
}

fn array<const N: usize>(sae: bool, name: &str) -> [u8; N] {
    vector(sae, name).try_into().unwrap()
}

/// The nonce of the recorded message 1 and 3.
fn anonce() -> [u8; 32] {
    std::array::from_fn(|i| 0x10 + i as u8)
}

fn station(sae: bool) -> Station {
    Station {
        aa: array(sae, "aa"),
        spa: array(sae, "spa"),
        mgmt: if sae { KeyMgmt::Sae } else { KeyMgmt::Psk },
        pmk: Pmk::from_bytes(array(sae, "pmk")),
        pmkid: None,
        ap_rsn: vector(sae, "rsn_ap"),
        rsn: vector(sae, "rsn_sta"),
        protects: sae,
    }
}

fn group(sae: bool, second: bool) -> GroupKeys {
    let (index, name, rsc) = if second {
        (2, "gtk2", 9)
    } else {
        (1, "gtk", 5)
    };
    let mut keys = GroupKeys::new(&[0; 32]);
    keys.gtk = GroupKey {
        index,
        key: Zeroizing::new(vector(sae, name)),
        rsc: [rsc, 0, 0, 0, 0, 0, 0, 0],
    };
    if sae {
        let name = if second { "igtk2" } else { "igtk" };
        keys.igtk = GroupKey {
            index: if second { 5 } else { 4 },
            key: Zeroizing::new(vector(sae, name)),
            rsc: [7, 0, 0, 0, 0, 0, 0, 0],
        };
    }
    keys
}

#[test]
fn the_recorded_handshakes_from_the_other_side() {
    for sae in [false, true] {
        let mut ap = Authenticator::new(station(sae), anonce());
        let (one, two) = (group(sae, false), group(sae, true));
        assert_eq!(ap.begin(0), vector(sae, "m1"));
        let m3 = ap.receive(&vector(sae, "m2"), &one, 10);
        assert_eq!(m3, Ok(ApStep::Send(vector(sae, "m3"))), "sae {sae}");
        assert!(!ap.is_open() && ap.regroup(&two, 11).is_none());
        let tk = Zeroizing::new(vector(sae, "tk"));
        assert_eq!(
            ap.receive(&vector(sae, "m4"), &one, 12),
            Ok(ApStep::Open { tk })
        );
        assert!(ap.is_open());
        assert_eq!(ap.regroup(&two, 1000), Some(vector(sae, "g1")));
        assert_eq!(
            ap.receive(&vector(sae, "g2"), &two, 1001),
            Ok(ApStep::Grouped)
        );
        assert_eq!(ap.poll(&two, 100_000), Due::Nothing(None));
        assert!(!format!("{ap:?}").contains("pmk"));
    }
}

/// A supplicant that knows `password` as `station` would.
fn supplicant(s: &Station, pmk: Pmk) -> Supplicant {
    let (ap, own) = (s.ap_rsn.clone(), s.rsn.clone());
    Supplicant::new(pmk, s.aa, s.spa, ap, own, [8; 32]).with_key_mgmt(s.mgmt)
}

fn send(step: Result<Step, WpaError>) -> Vec<u8> {
    match step {
        Ok(Step::Send(f)) => f,
        other => panic!("{other:?}"),
    }
}

#[test]
fn lost_messages_are_sent_again_and_any_copy_may_be_answered() {
    let s = station(true);
    let mut ap = Authenticator::new(s.clone(), [3; 32]);
    let mut sta = supplicant(&s, s.pmk.clone());
    let keys = GroupKeys::new(&[7; 32]);
    let first = ap.begin(0);
    assert_eq!(ap.poll(&keys, 99), Due::Nothing(Some(100)));
    let Due::Send(second) = ap.poll(&keys, 100) else {
        panic!("message 1 again")
    };
    assert_ne!(first, second, "with a counter of its own");
    // the station answers the first copy late, then the second one, too
    let (late, again) = (send(sta.receive(&first)), send(sta.receive(&second)));
    let Ok(ApStep::Send(lost)) = ap.receive(&late, &keys, 150) else {
        panic!("message 3")
    };
    assert_eq!(ap.receive(&again, &keys, 151), Err(WpaError::Replay));
    let Due::Send(m3) = ap.poll(&keys, 250) else {
        panic!("message 3 again")
    };
    assert_ne!(lost, m3);
    let Ok(Step::Complete {
        reply,
        tk,
        group,
        igtk,
    }) = sta.receive(&m3)
    else {
        panic!("message 4")
    };
    assert_eq!((group.index, group.key), (1, keys.gtk.key.clone()));
    assert_eq!(igtk.unwrap().key, keys.igtk.key);
    assert_eq!(ap.receive(&reply, &keys, 260), Ok(ApStep::Open { tk }));
    // the same message 4 once more opens nothing again
    assert_eq!(ap.receive(&reply, &keys, 261), Err(WpaError::Unexpected));
    // new keys for all, under the other index
    let next = keys.next(&[9; 32]);
    assert_eq!((next.gtk.index, next.igtk.index), (2, 5));
    let back = next.next(&[1; 32]);
    assert_eq!((back.gtk.index, back.igtk.index), (1, 4));
    let g1 = ap.regroup(&next, 5000).unwrap();
    let Ok(Step::Rekey { reply, group, igtk }) = sta.receive(&g1) else {
        panic!("group message 2")
    };
    assert_eq!(
        (group.index, group.key, igtk.unwrap().index),
        (2, next.gtk.key.clone(), 5)
    );
    assert_eq!(ap.receive(&reply, &next, 5001), Ok(ApStep::Grouped));
}

#[test]
fn a_station_that_does_not_answer_is_given_up() {
    let mut ap = Authenticator::new(station(false), [3; 32]);
    let keys = GroupKeys::new(&[7; 32]);
    ap.begin(0);
    let mut counters = vec![1];
    for now in [100, 1100, 2100] {
        let Due::Send(copy) = ap.poll(&keys, now) else {
            panic!("a copy at {now}")
        };
        counters.push(KeyFrame::parse(&copy).unwrap().replay);
    }
    assert_eq!(counters, [1, 2, 3, 4]);
    assert_eq!(ap.poll(&keys, 3099), Due::Nothing(Some(3100)));
    assert_eq!(ap.poll(&keys, 3100), Due::GiveUp);
}

#[test]
fn a_wrong_password_a_downgrade_and_forged_answers_open_nothing() {
    let s = station(false);
    let keys = GroupKeys::new(&[7; 32]);
    let mut ap = Authenticator::new(s.clone(), [3; 32]);
    let m1 = ap.begin(0);
    let wrong = Pmk::from_passphrase("falsches Kennwort", b"UltarTest").unwrap();
    let m2 = send(supplicant(&s, wrong).receive(&m1));
    assert_eq!(ap.receive(&m2, &keys, 1), Err(WpaError::BadMic));
    // it asked for something else when it associated
    let mut other = s.clone();
    other.rsn = vector(true, "rsn_sta");
    let m2 = send(supplicant(&other, s.pmk.clone()).receive(&m1));
    assert_eq!(ap.receive(&m2, &keys, 2), Err(WpaError::RsnMismatch));
    // the right one still gets in; a frame of the access point's own kind and a request do not
    assert_eq!(ap.receive(&m1, &keys, 3), Err(WpaError::Unexpected));
    let mut sta = supplicant(&s, s.pmk.clone());
    let m2 = send(sta.receive(&m1));
    let mut request = KeyFrame::parse(&m2).unwrap();
    request.info |= info::REQUEST;
    assert_eq!(
        ap.receive(&request.to_bytes(), &keys, 4),
        Err(WpaError::Unexpected)
    );
    let Ok(ApStep::Send(m3)) = ap.receive(&m2, &keys, 5) else {
        panic!("message 3")
    };
    let Ok(Step::Complete { reply, .. }) = sta.receive(&m3) else {
        panic!("message 4")
    };
    let mut forged = reply.clone();
    forged[90] ^= 1;
    assert_eq!(ap.receive(&forged, &keys, 6), Err(WpaError::BadMic));
    let mut old = KeyFrame::parse(&reply).unwrap();
    old.replay = 1;
    assert_eq!(ap.receive(&old.to_bytes(), &keys, 7), Err(WpaError::Replay));
    assert!(!ap.is_open());
    assert!(matches!(
        ap.receive(&reply, &keys, 8),
        Ok(ApStep::Open { .. })
    ));
}

#[test]
fn message_1_names_the_key_of_the_exchange() {
    let mut s = station(true);
    s.pmkid = Some([0xab; 16]);
    let m1 = Authenticator::new(s, [3; 32]).begin(0);
    let f = KeyFrame::parse(&m1).unwrap();
    assert_eq!(f.data[..6], [0xdd, 20, 0x00, 0x0f, 0xac, 4]);
    assert_eq!(f.data[6..], [0xab; 16]);
}

#[test]
fn broken_frames_never_panic() {
    let keys = GroupKeys::new(&[7; 32]);
    let good = vector(false, "m2");
    let mut seed = 0x2545_f491u32;
    for _ in 0..3000 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut ap = Authenticator::new(station(false), anonce());
        ap.begin(0);
        let mut t = good.clone();
        let at = seed as usize % t.len();
        t[at] ^= (seed >> 8) as u8 | 1;
        t.truncate(at + (seed as usize >> 20) % (t.len() - at + 1));
        assert!(ap.receive(&t, &keys, 1).is_err(), "byte {at}");
    }
}
