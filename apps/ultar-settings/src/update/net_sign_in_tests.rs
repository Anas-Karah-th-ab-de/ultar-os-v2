//! Tests of the sign-in's files and of what must be said before it is sent.

use super::*;

#[test]
fn a_certificate_is_taken_as_text_or_binary_and_nothing_else() {
    let pem = "# our CA\n-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";
    assert_eq!(certificate_of(pem.as_bytes()).as_deref(), Some(pem));
    assert_eq!(certificate_of(b"-----BEGIN PRIVATE KEY-----"), None);
    // binary: 0x30 0x82 and the length of the rest
    let mut der = vec![0x30, 0x82, 0x00, 0x64];
    der.extend((0..100u8).map(|n| n.wrapping_mul(7) | 0x80));
    let made = certificate_of(&der).unwrap();
    let lines: Vec<&str> = made.lines().collect();
    assert_eq!(lines[0], "-----BEGIN CERTIFICATE-----");
    assert!(
        lines[1].len() == 64 && lines[1].starts_with("MIIAZ"),
        "{made}"
    );
    assert_eq!(lines.last(), Some(&"-----END CERTIFICATE-----"));
    der.pop();
    assert_eq!(certificate_of(&der), None, "cut short");
    assert_eq!(certificate_of(&[0xff, 0xd8, 0xff]), None);
    // RFC 4648, section 10
    for (plain, coded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
    ] {
        let made: String = base64(plain.as_bytes()).into_iter().collect();
        assert_eq!(made, coded);
    }
}

#[test]
fn what_is_missing_is_said_at_its_field_and_the_server_is_always_checked() {
    let mut s = SignIn::default();
    let field = |s: &SignIn| missing(s).map(|(field, _)| field);
    assert_eq!(field(&s), Some(Some(SignInField::Identity)));
    s.identity = "anna@firma.example".into();
    assert_eq!(field(&s), Some(Some(SignInField::Password)));
    s.password = Some(Secret::new("geheim".into()));
    assert_eq!(
        field(&s),
        Some(Some(SignInField::Domain)),
        "who the server is"
    );
    s.domain = Some("radius.firma.example".into());
    assert_eq!(field(&s), None);
    s.method = SignInMethod::Certificate;
    assert_eq!(field(&s), Some(None), "certificate and key");
    (s.certificate, s.key) = (Some("c".into()), Some(Secret::new("k".into())));
    assert_eq!(field(&s), None);
    (s.domain, s.authority) = (None, Some("ca".into()));
    assert_eq!(field(&s), None);
}

#[test]
fn a_key_with_a_password_is_refused_by_name() {
    let locked = b"-----BEGIN ENCRYPTED PRIVATE KEY-----\nMII\n".to_vec();
    let why = key_of(locked).unwrap_err();
    assert_eq!(why, "app.settings.signin.file.locked_key");
    assert!(key_of(b"-----BEGIN CERTIFICATE-----".to_vec()).is_err());
    assert!(key_of(b"-----BEGIN PRIVATE KEY-----\nMII\n".to_vec()).is_ok());
}
