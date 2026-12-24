use super::*;

fn signer(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn public(n: u8) -> Key {
    signer(n).verifying_key().to_bytes()
}

fn tpm(n: u8) -> TpmKey {
    TpmKey::parse(&hex(&[n; 32])).unwrap()
}

const ROOT: u8 = 1;
const LINE_KEY: u8 = 2;

fn line() -> Line {
    Line {
        key: public(LINE_KEY),
        model: "KM1".into(),
        numbers: (100, 199),
        time: (1000, 2000),
    }
}

fn certificate(device: &Maker, number: u32, made: u64) -> Certificate {
    Certificate {
        serial: SerialNumber::new("KM1", "A0", number).unwrap(),
        key: device.key(),
        made,
    }
}

/// Signs with the key of seed `n`.
fn with(n: u8) -> impl Fn(&[u8]) -> Result<[u8; 64], Refusal> {
    move |message| Ok(signer(n).sign(message).to_bytes())
}

fn issued_as(device: &Certificate, line_key: u8) -> String {
    let line_text = line().certify(with(ROOT)).unwrap();
    issue(&line(), &line_text, device, with(line_key)).unwrap()
}

fn issued(device: &Maker, number: u32, made: u64) -> String {
    issued_as(&certificate(device, number, made), LINE_KEY)
}

#[test]
fn a_device_of_the_line_is_known_by_the_root_alone() {
    let device = Maker::of(&tpm(7));
    let text = issued(&device, 123, 1500);
    let found = check(&text, &[public(9), public(ROOT)]).unwrap();
    assert_eq!(found, certificate(&device, 123, 1500));
    assert_eq!(device.owns(&found), Ok(()));
    let proof = device.prove("heute 12:00");
    assert_eq!(check_proof(&found, "heute 12:00", &proof), Ok(()));
    assert_eq!(check_request(&device.request()), Ok(device.key()));
}

#[test]
fn nobody_else_can_make_or_use_one() {
    let device = Maker::of(&tpm(7));
    let text = issued(&device, 123, 1500);
    // no root, another root, another line key
    assert_eq!(check(&text, &[]), Err(Refusal::Root));
    assert_eq!(check(&text, &[public(9)]), Err(Refusal::Root));
    let forged = issued_as(&certificate(&device, 123, 1500), 9);
    assert_eq!(check(&forged, &[public(ROOT)]), Err(Refusal::Signature));
    // on another machine, and its answers
    let found = check(&text, &[public(ROOT)]).unwrap();
    let other = Maker::of(&tpm(8));
    assert_eq!(other.owns(&found), Err(Refusal::OtherDevice));
    let proof = other.prove("x");
    assert_eq!(check_proof(&found, "x", &proof), Err(Refusal::Signature));
    let old = device.prove("gestern");
    assert_eq!(check_proof(&found, "heute", &old), Err(Refusal::Signature));
}

#[test]
fn a_line_gives_only_what_the_root_allowed() {
    let device = Maker::of(&tpm(7));
    for (number, made, want) in [
        (100, 1000, true),
        (199, 2000, true),
        (99, 1500, false),
        (200, 1500, false),
        (123, 999, false),
        (123, 2001, false),
    ] {
        let got = check(&issued(&device, number, made), &[public(ROOT)]);
        let want = (!want).then_some(Refusal::Range);
        assert_eq!(got.err(), want, "{number} {made}");
    }
    let mut other = certificate(&device, 123, 1500);
    other.serial = SerialNumber::new("KM2", "A0", 123).unwrap();
    let text = issued_as(&other, LINE_KEY);
    assert_eq!(check(&text, &[public(ROOT)]), Err(Refusal::Range));
}

/// Every single character of a certificate counts, the white space too.
#[test]
fn no_changed_character_is_accepted() {
    let device = Maker::of(&tpm(7));
    let text = issued(&device, 123, 1500);
    for (at, c) in text.trim_end().char_indices() {
        let new = match c {
            ' ' => "\n",
            '\n' => " ",
            '0' => "1",
            _ => "0",
        };
        let mut bad = text.clone();
        bad.replace_range(at..at + 1, new);
        assert!(check(&bad, &[public(ROOT)]).is_err(), "{at} {c:?} {new:?}");
    }
    for bad in ["", "\n", &format!("{text}{text}"), &"x ".repeat(2000)] {
        assert!(check(bad, &[public(ROOT)]).is_err());
    }
}

#[test]
fn a_request_is_signed_by_its_own_key() {
    let request = Maker::of(&tpm(7)).request();
    let other = hex(&Maker::of(&tpm(8)).key());
    let own = hex(&Maker::of(&tpm(7)).key());
    let swapped = request.replace(&own, &other);
    assert_eq!(check_request(&swapped), Err(Refusal::Signature));
    assert_eq!(check_request(&request.repeat(2)), Err(Refusal::Form));
    assert_eq!(check_request("ultar-km-request-v1"), Err(Refusal::Form));
}

/// The layout is fixed: root, line and device key from known seeds.
#[test]
fn the_statements_stay_the_same() {
    let message = line().message();
    assert!(message.starts_with(b"ultar-km-line-v1\0"));
    assert_eq!(message.len(), 17 + 32 + 2 + 3 + 4 + 4 + 8 + 8);
    let serial = SerialNumber::new("KM1", "A0", 123).unwrap();
    let message = device_message(&public(LINE_KEY), &public(3), 1500, &serial);
    assert_eq!(message.len(), 19 + 32 + 32 + 8 + 2 + 15);
    // no label begins another one
    let labels = [LINE, DEVICE, REQUEST, PROOF].map(|l| format!("{l}\0"));
    for (i, a) in labels.iter().enumerate() {
        for (j, b) in labels.iter().enumerate() {
            assert!(i == j || !b.starts_with(a));
        }
    }
}

#[test]
fn roots_come_from_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert!(roots(&dir.path().join("none")).is_empty());
    let text = format!("# the root of 2026\n{}\nnot a key\n", hex(&public(ROOT)));
    std::fs::write(dir.path().join("a.ed25519"), text).unwrap();
    std::fs::write(dir.path().join("README"), hex(&public(9))).unwrap();
    assert_eq!(roots(dir.path()), [public(ROOT)]);
}
