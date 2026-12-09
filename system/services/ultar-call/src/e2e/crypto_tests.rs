use super::*;
use ed25519_dalek::{Signer, SigningKey};

fn device(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

/// Runs a whole handshake: both sides' keys and the transcript.
fn handshake() -> (CallKeys, CallKeys, Transcript, SigningKey, SigningKey) {
    let (a, b) = (device(1), device(2));
    let (ea, eb) = (Ephemeral::new(), Ephemeral::new());
    let t = Transcript {
        call: [7; CALL_ID],
        ea: ea.public,
        eb: eb.public,
        da: a.verifying_key().to_bytes(),
        db: b.verifying_key().to_bytes(),
    };
    let ka = keys(ea, &t.eb, &t, Role::Caller).unwrap();
    let kb = keys(eb, &t.ea, &t, Role::Callee).unwrap();
    (ka, kb, t, a, b)
}

#[test]
fn both_sides_get_matching_keys_one_per_direction() {
    let (mut ka, mut kb, t, _, _) = handshake();
    assert_eq!(ka.transcript, kb.transcript);
    assert_eq!(ka.transcript, t.hash());
    let m = ka.signal_out.seal(b"x", b"hello");
    assert_eq!(kb.signal_in.open(b"x", &m).unwrap(), b"hello");
    let v = kb.media.as_mut().unwrap().out.seal(b"", b"voice");
    assert_eq!(
        ka.media.as_mut().unwrap().inn.open(b"", &v).unwrap(),
        b"voice"
    );
    // a key of one direction does not open the other
    let back = kb.signal_out.seal(b"x", b"r");
    assert!(kb.signal_in.open(b"x", &back).is_err());
    // signalling and media keys differ
    let s = ka.signal_out.seal(b"", b"s");
    assert!(kb.media.as_mut().unwrap().inn.open(b"", &s).is_err());
}

#[test]
fn a_message_is_taken_once_and_unchanged_only() {
    let (ka, kb, _, _, _) = handshake();
    let (mut out, mut inn) = (ka.media.unwrap().out, kb.media.unwrap().inn);
    let m = out.seal(b"aad", b"frame");
    assert!(inn.open(b"other", &m).is_err(), "aad is bound");
    let mut changed = m.clone();
    changed[10] ^= 1;
    assert!(inn.open(b"aad", &changed).is_err());
    assert!(inn.open(b"aad", &m).is_ok());
    assert_eq!(inn.open(b"aad", &m), Err(CryptoError::Open), "replay");
    assert!(inn.open(b"aad", &m[..5]).is_err());
}

#[test]
fn signatures_bind_the_whole_transcript() {
    let (_, _, t, a, b) = handshake();
    let sig = b.sign(&t.to_sign()).to_bytes();
    assert_eq!(verify(&t, &t.db, &sig), Ok(()));
    assert_eq!(verify(&t, &t.da, &sig), Err(CryptoError::BadSignature));
    let mut other = t;
    other.ea[0] ^= 1;
    assert_eq!(verify(&other, &t.db, &sig), Err(CryptoError::BadSignature));
    // a signature without the label (as another protocol would make it) is refused
    let bare = b.sign(&t.hash()).to_bytes();
    assert_eq!(verify(&t, &t.db, &bare), Err(CryptoError::BadSignature));
    assert_eq!(verify(&t, &t.db, &[0; 3]), Err(CryptoError::Malformed));
    let _ = a;
}

#[test]
fn a_server_that_swaps_an_ephemeral_key_gets_different_keys() {
    let (ea, eb, mitm) = (Ephemeral::new(), Ephemeral::new(), Ephemeral::new());
    let t = Transcript {
        call: [1; CALL_ID],
        ea: ea.public,
        eb: eb.public,
        da: [3; 32],
        db: [4; 32],
    };
    let mut ka = keys(ea, &t.eb, &t, Role::Caller).unwrap();
    // the callee saw the server's key instead of the caller's
    let seen = Transcript {
        ea: mitm.public,
        ..t
    };
    let mut kb = keys(eb, &seen.ea, &seen, Role::Callee).unwrap();
    assert_ne!(ka.transcript, kb.transcript);
    let m = ka.signal_out.seal(b"", b"x");
    assert!(kb.signal_in.open(b"", &m).is_err());
    assert!(
        keys(Ephemeral::new(), &[0; 32], &t, Role::Caller).is_err(),
        "low-order key"
    );
}

#[test]
fn the_safety_number_is_the_same_on_both_sides() {
    let (a, b) = ([1u8; 32], [2u8; 32]);
    let n = safety_number(&a, &b);
    assert_eq!(n, safety_number(&b, &a));
    assert_eq!(n.split(' ').count(), 12);
    assert!(n
        .split(' ')
        .all(|g| g.len() == 5 && g.bytes().all(|c| c.is_ascii_digit())));
    assert_ne!(n, safety_number(&a, &[3; 32]));
}

fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// RFC 5869, test case 1 (HKDF-SHA-256): the key derivation itself is the standard one.
#[test]
fn hkdf_sha256_matches_rfc5869_test_case_1() {
    let ikm = [0x0b; 22];
    let salt: Vec<u8> = (0x00..=0x0c).collect();
    let info: Vec<u8> = (0xf0..=0xf9).collect();
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut okm = [0u8; 42];
    hk.expand(&info, &mut okm).unwrap();
    assert_eq!(
        hex_of(&okm),
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
    );
}

/// Fixed inputs give fixed keys, transcript and safety number: what an earlier version of
/// this service derived, it derives now (a call between two versions keeps working).
#[test]
fn keys_transcript_and_safety_number_stay_bit_identical() {
    let mut s = Sealer {
        aead: derive(&[0x11; 32], &[0x22; 32], b"siga2b"),
        next: 0,
    };
    let t = Transcript {
        call: [7; CALL_ID],
        ea: [1; 32],
        eb: [2; 32],
        da: [3; 32],
        db: [4; 32],
    };
    // Recorded with hkdf 0.12 / sha2 0.10.
    assert_eq!(
        hex_of(&s.seal(b"x", b"hello")),
        "000000000000000079855bc6b95ef4ae315aeb911ce953ee2684d925d3"
    );
    assert_eq!(
        hex_of(&t.hash()),
        "7c7bc27fe04785078596e770a23d3b2cd73608eb3aacc334cbef030472fdd96b"
    );
    assert_eq!(
        safety_number(&[5; 32], &[6; 32]),
        "54060 90287 67059 91497 31961 74760 12307 29194 56964 08195 13670 00939"
    );
}
