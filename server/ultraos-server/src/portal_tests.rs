use super::*;
use ed25519_dalek::{Signer, SigningKey};

const SUB: &str = "0192f0a0-0000-7000-8000-00000000000a";

fn sign(key: &SigningKey, v: &Value) -> String {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let p = b64.encode(v.to_string());
    let mut msg = LABEL.to_vec();
    msg.extend_from_slice(p.as_bytes());
    format!("{p}.{}", b64.encode(key.sign(&msg).to_bytes()))
}

fn claims(now: i64) -> Value {
    json!({"iss":"code-craft.tech","aud":"ultar","use":"login","act":"","sub":SUB,
           "email":"a@b.example","name":"A","kind":"customer","iat":now,"exp":now+300,"jti":"j1"})
}

#[test]
fn verify_checks_signature_label_time_and_shape() {
    let key = SigningKey::from_bytes(&[1u8; 32]);
    let public = key.verifying_key().to_bytes();
    let now = 1_800_000_000;
    let good = sign(&key, &claims(now));
    assert_eq!(verify(&public, &good, "login", "", now).unwrap().sub, SUB);
    assert!(verify(&public, &good, "service", "", now).is_none());
    assert!(
        verify(&public, &good, "login", "", now + 300).is_none(),
        "expired"
    );
    assert!(
        verify(&public, &good, "login", "", now - 120).is_none(),
        "from the future"
    );

    // the signature covers the label: a bare signature over the payload is refused
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let p = b64.encode(claims(now).to_string());
    let bare = format!("{p}.{}", b64.encode(key.sign(p.as_bytes()).to_bytes()));
    assert!(verify(&public, &bare, "login", "", now).is_none());

    for (field, value) in [
        ("aud", json!("andere")),
        ("kind", json!("staff")),
        ("sub", json!("kein-uuid")),
        ("email", json!("ohne-at")),
        ("jti", json!("")),
    ] {
        let mut c = claims(now);
        c[field] = value;
        assert!(
            verify(&public, &sign(&key, &c), "login", "", now).is_none(),
            "{field}"
        );
    }
    assert!(verify(&public, &"x".repeat(MAX_ASSERTION + 1), "login", "", now).is_none());
}

#[test]
fn a_sign_in_is_remembered_until_it_expires() {
    let db = crate::db::Db::open(":memory:").unwrap();
    let conn = db.lock();
    let a: Assertion = serde_json::from_value(claims(100)).unwrap();
    assert!(remember(&conn, &a, 100).unwrap());
    assert!(!remember(&conn, &a, 150).unwrap());
    // long gone: the row is purged, but the assertion itself would be refused as expired anyway
    assert!(remember(&conn, &a, 100 + 300 + CLOCK_SKEW_SECS + 1).unwrap());
}

#[test]
fn keys_parse_only_with_32_bytes() {
    assert!(
        PortalConfig::parse_key(&base64::engine::general_purpose::STANDARD.encode([3u8; 32]))
            .is_some()
    );
    assert!(PortalConfig::parse_key("AAAA").is_none());
    assert!(PortalConfig::parse_key("kein base64!").is_none());
}
