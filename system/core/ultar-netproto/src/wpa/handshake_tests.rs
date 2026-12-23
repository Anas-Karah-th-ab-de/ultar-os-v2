use super::*;
use crate::wpa::rsn::supplicant_element;

/// The recorded handshake of `tests/vectors/handshake.txt` (made by an
/// independent reference: Python hashlib/hmac and `cryptography`'s AES key
/// wrap, see `gen_handshake.py`).
fn vector(name: &str) -> Vec<u8> {
    named(include_str!("../../tests/vectors/handshake.txt"), name)
}

/// The bytes of the line `name` of a vector file.
fn named(text: &str, name: &str) -> Vec<u8> {
    let line = text
        .lines()
        .find(|l| l.split(' ').next() == Some(name))
        .unwrap();
    let hex = line.split(' ').nth(1).unwrap();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn mac(name: &str) -> Mac {
    vector(name).try_into().unwrap()
}

fn supplicant() -> Supplicant {
    let pmk = Pmk::from_bytes(vector("pmk").try_into().unwrap());
    Supplicant::new(
        pmk,
        mac("aa"),
        mac("spa"),
        vector("rsn_ap"),
        supplicant_element(),
        vector("snonce").try_into().unwrap(),
    )
}

#[test]
fn the_recorded_handshake_gives_the_same_answers_and_keys() {
    let pass = String::from_utf8(vector("passphrase")).unwrap();
    let pmk = Pmk::from_passphrase(&pass, &vector("ssid")).unwrap();
    assert_eq!(pmk.expose().to_vec(), vector("pmk"));
    assert_eq!(supplicant_element(), vector("rsn_sta"));
    let mut s = supplicant();
    assert_eq!(s.receive(&vector("m1")), Ok(Step::Send(vector("m2"))));
    match s.receive(&vector("m3")).unwrap() {
        Step::Complete {
            reply, tk, group, ..
        } => {
            assert_eq!(reply, vector("m4"));
            assert_eq!(tk.to_vec(), vector("tk"));
            assert_eq!(group.index, 1);
            assert_eq!(group.key.to_vec(), vector("gtk"));
            assert_eq!(group.rsc, [5, 0, 0, 0, 0, 0, 0, 0]);
            assert!(!format!("{group:?}").contains("0011"));
        }
        other => panic!("{other:?}"),
    }
    assert!(s.complete());
    match s.receive(&vector("g1")).unwrap() {
        Step::Rekey { reply, group, .. } => {
            assert_eq!(reply, vector("g2"));
            assert_eq!((group.index, group.key.to_vec()), (2, vector("gtk2")));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn keys_are_never_installed_twice() {
    let mut s = supplicant();
    s.receive(&vector("m1")).unwrap();
    assert!(matches!(
        s.receive(&vector("m3")),
        Ok(Step::Complete { .. })
    ));
    // The same message 3 again: a replay.
    assert_eq!(s.receive(&vector("m3")), Err(WpaError::Replay));
    // The group message twice: the second is a replay; a new group message
    // with the same key is answered, not installed (tested via the parts).
    assert!(matches!(s.receive(&vector("g1")), Ok(Step::Rekey { .. })));
    assert_eq!(s.receive(&vector("g1")), Err(WpaError::Replay));
    // Message 1 after the handshake is taken on a link only (`receive_linked`).
    assert_eq!(s.receive(&vector("m1")), Err(WpaError::Unexpected));
}

/// A message 1 or 3 of a renewal with the nonce `anonce`; message 3 under the key `ptk`.
fn renewal(replay: u64, anonce: u8, ptk: Option<&Ptk>) -> Vec<u8> {
    let mut f = KeyFrame::parse(&vector(if ptk.is_some() { "m3" } else { "m1" })).unwrap();
    f.replay = replay;
    f.nonce = [anonce; 32];
    let Some(ptk) = ptk else {
        return f.to_bytes();
    };
    let old: [u8; 16] = vector("kek").try_into().unwrap();
    let plain = unwrap(&old, &f.data).unwrap();
    let new: [u8; 16] = ptk.kek().try_into().unwrap();
    let mut data = vec![0u8; plain.len() + 8];
    KwAes128::new(&new.into())
        .wrap_key(&plain, &mut data)
        .unwrap();
    f.data = data;
    f.sign(ptk.kck())
}

#[test]
fn the_pairwise_key_is_renewed_inside_a_connection() {
    let mut s = supplicant();
    s.receive(&vector("m1")).unwrap();
    s.receive(&vector("m3")).unwrap();
    let pmk = Pmk::from_bytes(vector("pmk").try_into().unwrap());
    let key = |anonce: u8, snonce: u8| {
        Ptk::derive(&pmk, &mac("aa"), &mac("spa"), &[anonce; 32], &[snonce; 32])
    };
    let answer = s.receive_linked(&renewal(20, 7, None), [8; 32]).unwrap();
    let Step::Send(m2) = answer else {
        panic!("{answer:?}")
    };
    let m2 = KeyFrame::parse(&m2).unwrap();
    assert_eq!((m2.nonce, m2.replay), ([8; 32], 20));
    assert!(m2.mic_ok(key(7, 8).kck()));
    // nothing has changed yet: a message 3 under another key is dropped
    let forged = renewal(21, 7, Some(&key(7, 9)));
    assert_eq!(s.receive_linked(&forged, [0; 32]), Err(WpaError::BadMic));
    // message 1 once more: the same nonce is answered
    let Ok(Step::Send(again)) = s.receive_linked(&renewal(21, 7, None), [9; 32]) else {
        panic!("message 1 again")
    };
    assert_eq!(KeyFrame::parse(&again).unwrap().nonce, [8; 32]);
    let m3 = renewal(22, 7, Some(&key(7, 8)));
    match s.receive_linked(&m3, [0; 32]).unwrap() {
        Step::Renewed {
            reply, tk, group, ..
        } => {
            assert_eq!(tk.to_vec(), key(7, 8).tk().to_vec());
            assert_eq!(group, None, "the group key in use is not installed again");
            assert!(KeyFrame::parse(&reply).unwrap().mic_ok(key(7, 8).kck()));
        }
        other => panic!("{other:?}"),
    }
    // the same message 3 and an old message 1 are replays: no key comes back
    assert_eq!(s.receive_linked(&m3, [0; 32]), Err(WpaError::Replay));
    let old = renewal(21, 7, None);
    assert_eq!(s.receive_linked(&old, [1; 32]), Err(WpaError::Replay));
}

#[test]
fn a_repeated_message_3_with_a_higher_counter_is_answered_without_keys() {
    let mut s = supplicant();
    s.receive(&vector("m1")).unwrap();
    s.receive(&vector("m3")).unwrap();
    let kck = vector("kck");
    let mut again = KeyFrame::parse(&vector("m3")).unwrap();
    again.replay += 5;
    let bytes = again.sign(&kck);
    match s.receive(&bytes).unwrap() {
        Step::Send(reply) => {
            assert_eq!(KeyFrame::parse(&reply).unwrap().replay, 7);
        }
        other => panic!("keys handed out twice: {other:?}"),
    }
}

#[test]
fn a_wrong_passphrase_fails_the_mic_of_message_3() {
    let pmk = Pmk::from_passphrase("not the password", &vector("ssid")).unwrap();
    let mut s = Supplicant::new(
        pmk,
        mac("aa"),
        mac("spa"),
        vector("rsn_ap"),
        supplicant_element(),
        vector("snonce").try_into().unwrap(),
    );
    assert!(matches!(s.receive(&vector("m1")), Ok(Step::Send(_))));
    assert_eq!(s.receive(&vector("m3")), Err(WpaError::BadMic));
    assert!(!s.complete());
}

#[test]
fn downgrade_changed_nonce_and_order_are_refused() {
    // Another RSN element than the beacon's: a downgrade.
    let pmk = Pmk::from_bytes(vector("pmk").try_into().unwrap());
    let mut s = Supplicant::new(
        pmk,
        mac("aa"),
        mac("spa"),
        supplicant_element(),
        supplicant_element(),
        vector("snonce").try_into().unwrap(),
    );
    s.receive(&vector("m1")).unwrap();
    assert_eq!(s.receive(&vector("m3")), Err(WpaError::RsnMismatch));
    // Message 3 before message 1, group key before the end.
    let mut s = supplicant();
    assert_eq!(s.receive(&vector("m3")), Err(WpaError::Unexpected));
    assert_eq!(s.receive(&vector("g1")), Err(WpaError::Unexpected));
    // Another ANonce in message 3.
    s.receive(&vector("m1")).unwrap();
    let mut m3 = KeyFrame::parse(&vector("m3")).unwrap();
    m3.nonce[0] ^= 1;
    assert_eq!(s.receive(&m3.to_bytes()), Err(WpaError::NonceMismatch));
    // A changed byte of the key data breaks the MIC.
    let mut bytes = vector("m3");
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert_eq!(s.receive(&bytes), Err(WpaError::BadMic));
    // Version 1 descriptors (TKIP) and frames without ACK are not answered.
    let mut m1 = KeyFrame::parse(&vector("m1")).unwrap();
    m1.info = (m1.info & !info::VERSION) | 1;
    assert_eq!(s.receive(&m1.to_bytes()), Err(WpaError::Unexpected));
    let mut m1 = KeyFrame::parse(&vector("m1")).unwrap();
    m1.info &= !info::ACK;
    assert_eq!(s.receive(&m1.to_bytes()), Err(WpaError::Unexpected));
    assert!(!format!("{s:?}").contains("pmk"));
}

#[test]
fn key_data_checks() {
    assert_eq!(unwrap(&[0; 16], &[0; 16]), Err(WpaError::BadKeyData));
    assert_eq!(unwrap(&[0; 16], &[0; 25]), Err(WpaError::BadKeyData));
    assert_eq!(unwrap(&[0; 16], &[0; 24]), Err(WpaError::BadKeyData));
    assert_eq!(gtk_kde(&[48, 0], GTK_LEN), Err(WpaError::BadKeyData));
    let mut kde = vec![0xdd, 22, 0x00, 0x0f, 0xac, 0x01, 0x00, 0x00];
    kde.extend_from_slice(&[7; 16]);
    assert_eq!(gtk_kde(&kde, GTK_LEN), Err(WpaError::BadKeyData), "index 0");
    kde[6] = 0x06; // index 2, Tx bit
    assert_eq!(gtk_kde(&kde, GTK_LEN).unwrap().0, 2);
    kde[1] = 21;
    kde.pop();
    assert_eq!(
        gtk_kde(&kde, GTK_LEN),
        Err(WpaError::BadKeyData),
        "short key"
    );
    for e in [
        WpaError::BadPassphrase,
        WpaError::BadSsid,
        WpaError::BadElement,
        WpaError::BadFrame,
        WpaError::Unexpected,
        WpaError::Replay,
        WpaError::BadMic,
        WpaError::NonceMismatch,
        WpaError::RsnMismatch,
        WpaError::BadKeyData,
    ] {
        assert!(!e.to_string().is_empty());
    }
}

#[test]
fn fuzzed_frames_never_panic() {
    let mut seed = 0x9e37_79b9u32;
    let base = [vector("m1"), vector("m3"), vector("g1")];
    for round in 0..3000 {
        let mut s = supplicant();
        if round % 2 == 1 {
            s.receive(&vector("m1")).unwrap();
        }
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut f = base[seed as usize % 3].clone();
        let at = (seed >> 4) as usize % f.len();
        f[at] ^= (seed >> 12) as u8 | 1;
        let _ = s.receive(&f);
    }
}

/// The recorded WPA3-Personal handshake of `tests/vectors/handshake_sae.txt` (independent
/// reference: `gen_handshake_sae.py`).
fn sae_vector(name: &str) -> Vec<u8> {
    named(include_str!("../../tests/vectors/handshake_sae.txt"), name)
}

#[test]
fn the_recorded_sae_handshake_gives_the_same_answers_and_keys() {
    use crate::wpa::rsn::supplicant_element_sae;
    use crate::wpa::KeyMgmt;
    assert_eq!(supplicant_element_sae(), sae_vector("rsn_sta"));
    let sup = |mgmt| {
        Supplicant::new(
            Pmk::from_bytes(sae_vector("pmk").try_into().unwrap()),
            sae_vector("aa").try_into().unwrap(),
            sae_vector("spa").try_into().unwrap(),
            sae_vector("rsn_ap"),
            supplicant_element_sae(),
            sae_vector("snonce").try_into().unwrap(),
        )
        .with_key_mgmt(mgmt)
    };
    // a WPA2 supplicant does not take frames of descriptor version 0
    assert_eq!(
        sup(KeyMgmt::Psk).receive(&sae_vector("m1")),
        Err(WpaError::Unexpected)
    );
    let mut s = sup(KeyMgmt::Sae);
    assert_eq!(
        s.receive(&sae_vector("m1")),
        Ok(Step::Send(sae_vector("m2")))
    );
    match s.receive(&sae_vector("m3")).unwrap() {
        Step::Complete {
            reply,
            tk,
            group,
            igtk,
        } => {
            assert_eq!(reply, sae_vector("m4"));
            assert_eq!(tk.to_vec(), sae_vector("tk"));
            assert_eq!((group.index, group.key.to_vec()), (1, sae_vector("gtk")));
            let igtk = igtk.unwrap();
            assert_eq!((igtk.index, igtk.key.to_vec()), (4, sae_vector("igtk")));
            assert_eq!(igtk.rsc, [7, 0, 0, 0, 0, 0, 0, 0]);
        }
        other => panic!("{other:?}"),
    }
    // message 3 again: answered, nothing installed again
    let mut again = KeyFrame::parse(&sae_vector("m3")).unwrap();
    again.replay += 1;
    assert_eq!(s.receive(&again.to_bytes()), Err(WpaError::BadMic));
    match s.receive(&sae_vector("g1")).unwrap() {
        Step::Rekey { reply, group, igtk } => {
            assert_eq!(reply, sae_vector("g2"));
            assert_eq!((group.index, group.key.to_vec()), (2, sae_vector("gtk2")));
            assert_eq!(
                igtk.map(|k| (k.index, k.key.to_vec())),
                Some((5, sae_vector("igtk2")))
            );
        }
        other => panic!("{other:?}"),
    }
}

/// The recorded handshake with a WPA/WPA2 mixed network of
/// `tests/vectors/handshake_mixed.txt` (independent reference: `gen_handshake_mixed.py`).
fn mixed_vector(name: &str) -> Vec<u8> {
    named(
        include_str!("../../tests/vectors/handshake_mixed.txt"),
        name,
    )
}

fn mixed_supplicant(own_rsn: Vec<u8>) -> Supplicant {
    Supplicant::new(
        Pmk::from_bytes(mixed_vector("pmk").try_into().unwrap()),
        mixed_vector("aa").try_into().unwrap(),
        mixed_vector("spa").try_into().unwrap(),
        mixed_vector("rsn_ap"),
        own_rsn,
        mixed_vector("snonce").try_into().unwrap(),
    )
}

#[test]
fn a_mixed_network_gives_a_ccmp_pairwise_key_and_a_tkip_group_key() {
    use crate::wpa::rsn::supplicant_element_matching;
    let own = supplicant_element_matching(&mixed_vector("rsn_ap"));
    // group TKIP as the network has it, pairwise CCMP: the element of message 2
    assert_eq!(own, mixed_vector("rsn_sta"));
    let mut s = mixed_supplicant(own);
    assert_eq!(
        s.receive(&mixed_vector("m1")),
        Ok(Step::Send(mixed_vector("m2")))
    );
    match s.receive(&mixed_vector("m3")).unwrap() {
        Step::Complete {
            reply,
            tk,
            group,
            igtk,
        } => {
            assert_eq!(reply, mixed_vector("m4"));
            assert_eq!(tk.to_vec(), mixed_vector("tk"));
            assert_eq!(tk.len(), 16, "the pairwise key is a CCMP key");
            // the 32 bytes in the order of the standard, nothing swapped or cut here
            assert_eq!((group.index, group.key.len()), (1, TKIP_GTK_LEN));
            assert_eq!(group.key.to_vec(), mixed_vector("gtk"));
            assert_eq!(group.rsc, [5, 0, 0, 0, 0, 0, 0, 0]);
            assert!(igtk.is_none());
            assert!(!format!("{group:?}").contains("a0a1"));
        }
        other => panic!("{other:?}"),
    }
    match s.receive(&mixed_vector("g1")).unwrap() {
        Step::Rekey { reply, group, .. } => {
            assert_eq!(reply, mixed_vector("g2"));
            assert_eq!((group.index, group.key.to_vec()), (2, mixed_vector("gtk2")));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_group_key_must_have_the_length_of_the_cipher_asked_for() {
    // asked for group CCMP (the plain element): the 32-byte key of message 3 is not taken;
    // the element of message 2 then differs from the recorded one, the keys do not
    let mut s = mixed_supplicant(supplicant_element());
    s.receive(&mixed_vector("m1")).unwrap();
    assert_eq!(s.receive(&mixed_vector("m3")), Err(WpaError::BadKeyData));
    assert!(!s.complete());
    // asked for group TKIP: a 16-byte group key is not taken either
    let mut kde = vec![0xdd, 22, 0x00, 0x0f, 0xac, 0x01, 0x01, 0x00];
    kde.extend_from_slice(&[7; 16]);
    assert_eq!(gtk_kde(&kde, TKIP_GTK_LEN), Err(WpaError::BadKeyData));
    kde[1] = 38;
    kde.extend_from_slice(&[8; 16]);
    let (index, key) = gtk_kde(&kde, TKIP_GTK_LEN).unwrap();
    assert_eq!((index, key.len()), (1, 32));
    assert_eq!(gtk_kde(&kde, GTK_LEN), Err(WpaError::BadKeyData));
}

/// Access points fill the EAPOL-Key IV of message 3 although the key data is AES-wrapped
/// (seen on two real ones: a copy of the first half of the ANonce, once counted up). The MIC
/// covers that field: message 3 must be accepted and message 4 sent - without it the access
/// point repeats message 3 and ends the connection (reasons 15 and 7 on the device).
#[test]
fn message_3_with_a_filled_key_iv_is_answered_with_message_4() {
    use crate::wpa::eapol::{with_iv, IV_AT};
    use crate::wpa::KeyMgmt;
    let iv_of = |m1: &[u8]| -> [u8; 16] { m1[17..33].try_into().unwrap() };
    // WPA2 (CCMP group key): the form of the second network
    let iv = iv_of(&vector("m1"));
    let m3 = with_iv(KeyMgmt::Psk, &vector("kck"), vector("m3"), iv);
    assert_ne!(m3, vector("m3"));
    assert_eq!(m3[IV_AT..IV_AT + 16], iv);
    let mut s = supplicant();
    assert_eq!(s.receive(&vector("m1")), Ok(Step::Send(vector("m2"))));
    match s.receive(&m3).unwrap() {
        Step::Complete {
            reply, tk, group, ..
        } => {
            assert_eq!(reply, vector("m4"));
            assert_eq!(tk.to_vec(), vector("tk"));
            assert_eq!(group.key.to_vec(), vector("gtk"));
        }
        other => panic!("{other:?}"),
    }
    assert!(s.complete());
    // the group message of such an access point
    let g1 = with_iv(KeyMgmt::Psk, &vector("kck"), vector("g1"), [0x5a; 16]);
    match s.receive(&g1).unwrap() {
        Step::Rekey { reply, .. } => assert_eq!(reply, vector("g2")),
        other => panic!("{other:?}"),
    }
    // a filled IV the MIC does not cover (changed on the way) is refused
    let mut s = supplicant();
    s.receive(&vector("m1")).unwrap();
    let mut forged = vector("m3");
    forged[IV_AT] ^= 1;
    assert_eq!(s.receive(&forged), Err(WpaError::BadMic));
    assert!(!s.complete());

    // WPA/WPA2 mixed (26-byte RSN element with two pairwise ciphers, TKIP group key): the
    // form of the first network. The vector file has no KCK: it is derived as the
    // supplicant derives it.
    let own = crate::wpa::rsn::supplicant_element_matching(&mixed_vector("rsn_ap"));
    let m1 = mixed_vector("m1");
    let anonce: [u8; 32] = m1[17..49].try_into().unwrap();
    let aa: Mac = mixed_vector("aa").try_into().unwrap();
    let spa: Mac = mixed_vector("spa").try_into().unwrap();
    let snonce: [u8; 32] = mixed_vector("snonce").try_into().unwrap();
    let pmk = Pmk::from_bytes(mixed_vector("pmk").try_into().unwrap());
    let ptk = Ptk::derive(&pmk, &aa, &spa, &anonce, &snonce);
    let m3 = with_iv(KeyMgmt::Psk, ptk.kck(), mixed_vector("m3"), iv_of(&m1));
    assert_ne!(m3, mixed_vector("m3"));
    let mut s = mixed_supplicant(own);
    assert_eq!(s.receive(&m1), Ok(Step::Send(mixed_vector("m2"))));
    match s.receive(&m3).unwrap() {
        Step::Complete { reply, group, .. } => {
            assert_eq!(reply, mixed_vector("m4"));
            assert_eq!(group.key.to_vec(), mixed_vector("gtk"));
        }
        other => panic!("{other:?}"),
    }
}

/// RFC 3394 4.1 (128-bit KEK, 128-bit key data): the unwrap gives exactly the known key, and a
/// changed byte is refused (the integrity check of the wrap).
#[test]
fn key_unwrap_matches_rfc3394_and_refuses_a_changed_byte() {
    let kek: Vec<u8> = (0u8..16).collect();
    let wrapped = [
        0x1f, 0xa6, 0x8b, 0x0a, 0x81, 0x12, 0xb4, 0x47, 0xae, 0xf3, 0x4b, 0xd8, 0xfb, 0x5a, 0x7b,
        0x82, 0x9d, 0x3e, 0x86, 0x23, 0x71, 0xd2, 0xcf, 0xe5,
    ];
    let plain = super::unwrap(&kek, &wrapped).unwrap();
    let want: Vec<u8> = (0u8..16).map(|i| i * 0x11).collect();
    assert_eq!(&plain[..], &want[..]);
    let mut bad = wrapped;
    bad[5] ^= 1;
    assert!(super::unwrap(&kek, &bad).is_err());
    assert!(super::unwrap(&kek[..15], &wrapped).is_err());
}
