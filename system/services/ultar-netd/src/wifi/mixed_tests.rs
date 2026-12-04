//! WPA/WPA2 mixed networks (the router mode "WPA/WPA2-Personal"): joined by the WPA2 half -
//! RSN element, PSK, CCMP pairwise - with the group cipher the network uses; WPA alone and
//! TKIP as the only pairwise cipher stay unsupported.

use super::fakes::*;
use super::*;
use std::sync::{Arc, Mutex};
use ultar_netproto::wpa::{Pmk, Ptk};

const PASS: &str = "mixed-mode-pass";
const BSSID: [u8; 6] = [2, 0, 0, 0, 0, 1];

/// The WPA (version 1) element of a mixed network: group TKIP, pairwise TKIP, PSK.
const WPA1: [u8; 24] = [
    221, 22, 0x00, 0x50, 0xf2, 0x01, 1, 0, 0x00, 0x50, 0xf2, 2, 1, 0, 0x00, 0x50, 0xf2, 2, 1, 0,
    0x00, 0x50, 0xf2, 2,
];

/// An RSN element with PSK, the group cipher `group` and the pairwise ciphers `pairwise`.
fn rsn(group: u8, pairwise: &[u8]) -> Vec<u8> {
    let mut b = vec![1, 0, 0x00, 0x0f, 0xac, group, pairwise.len() as u8, 0];
    for p in pairwise {
        b.extend_from_slice(&[0x00, 0x0f, 0xac, *p]);
    }
    b.extend_from_slice(&[1, 0, 0x00, 0x0f, 0xac, 2, 0, 0]);
    let mut e = vec![48, b.len() as u8];
    e.extend(b);
    e
}

/// A rig whose only access point sends `elements` after its name "mixed".
fn rig(tag: &str, elements: Vec<u8>) -> Rig {
    let dir = std::env::temp_dir().join(format!("netd-mixed-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let air = Air {
        aps: vec![ap(1, b"mixed", -4000, Some(PASS), Some(elements))],
        ..Air::default()
    };
    Rig::open(dir, Arc::new(Mutex::new(air)))
}

fn with_wpa1(mut rsn: Vec<u8>) -> Vec<u8> {
    rsn.extend_from_slice(&WPA1);
    rsn
}

fn security_seen(r: &mut Rig) -> Security {
    let (tx, rx) = std::sync::mpsc::channel();
    r.core
        .command(Command::Scan(Box::new(move |a| tx.send(a).unwrap())), r.now);
    r.wait(&rx).unwrap()[0].security
}

#[test]
fn a_mixed_network_with_a_tkip_group_is_joined_by_its_wpa2_half() {
    let mut r = rig("tkip", with_wpa1(rsn(2, &[2, 4])));
    assert_eq!(security_seen(&mut r), Security::Wpa2Personal);
    assert_eq!(r.join("mixed", Some(PASS), true), JoinOutcome::Connected);
    // group TKIP as the network has it, pairwise CCMP only, PSK: in the association request
    // and the same bytes in message 2
    let own = vec![
        48, 20, 1, 0, 0, 0x0f, 0xac, 2, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0,
    ];
    let air = r.air.lock().unwrap();
    assert_eq!(air.rsn_sent, vec![own.clone(), own]);
    assert!(air.done, "message 4 checked by the access point");
    // the pairwise key is the 16-byte CCMP key; the group key the 32 bytes of the standard
    let pmk = Pmk::from_passphrase(PASS, b"mixed").unwrap();
    let ptk = Ptk::derive(&pmk, &BSSID, &STA, &ANONCE, &[1u8; 32]);
    assert_eq!(air.keys.len(), 2);
    assert_eq!(air.keys[0], (Some(BSSID), 0, ptk.tk().to_vec()));
    assert_eq!(air.keys[1], (None, 1, TKIP_GTK.to_vec()));
    assert_eq!(air.authorized, vec![BSSID]);
    drop(air);
    // a new TKIP group key is installed, a CCMP-sized one is not taken on this connection
    let mut next = TKIP_GTK;
    next[0] ^= 0xff;
    r.air.lock().unwrap().rekey(&next);
    r.run(200);
    assert_eq!(r.air.lock().unwrap().keys[2], (None, 2, next.to_vec()));
    r.air.lock().unwrap().rekey(&[0x99; 16]);
    r.run(200);
    assert_eq!(r.air.lock().unwrap().keys.len(), 3);
}

#[test]
fn the_saved_key_of_a_mixed_network_is_the_wpa2_key() {
    let mut r = rig("saved", with_wpa1(rsn(2, &[2, 4])));
    assert_eq!(r.join("mixed", Some(PASS), true), JoinOutcome::Connected);
    assert_eq!(r.core.saved.names(), vec!["mixed"]);
    // the stored entry joins again without the password, as with any WPA2 network
    assert_eq!(r.join("mixed", None, false), JoinOutcome::Connected);
    assert_eq!(r.air.lock().unwrap().keys.len(), 4);
    assert_eq!(
        r.join("mixed", Some("not the password"), false),
        JoinOutcome::WrongPassword
    );
}

#[test]
fn a_mixed_network_with_a_ccmp_group_is_plain_wpa2() {
    let mut r = rig("ccmp", with_wpa1(rsn(4, &[4])));
    assert_eq!(security_seen(&mut r), Security::Wpa2Personal);
    assert_eq!(r.join("mixed", Some(PASS), false), JoinOutcome::Connected);
    let air = r.air.lock().unwrap();
    assert_eq!(air.rsn_sent[0][7], 4, "group CCMP asked for");
    assert_eq!(air.keys[1], (None, 1, GTK.to_vec()));
}

#[test]
fn wpa_alone_and_tkip_as_the_only_pairwise_cipher_stay_unsupported() {
    for (tag, elements, security) in [
        ("wpa1", WPA1.to_vec(), Security::Legacy),
        ("tkip-only", with_wpa1(rsn(2, &[2])), Security::Other),
        ("wep-group", rsn(1, &[4]), Security::Other),
    ] {
        let mut r = rig(tag, elements);
        assert_eq!(security_seen(&mut r), security, "{tag}");
        assert_eq!(
            r.join("mixed", Some(PASS), true),
            JoinOutcome::Unsupported,
            "{tag}"
        );
        let air = r.air.lock().unwrap();
        assert_eq!((air.connects, air.keys.len()), (0, 0), "{tag}");
        assert!(air.rsn_sent.is_empty() && r.core.saved.is_empty(), "{tag}");
    }
}
