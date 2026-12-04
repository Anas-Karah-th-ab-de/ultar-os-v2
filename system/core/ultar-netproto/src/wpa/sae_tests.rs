use super::*;

/// The recorded exchange of `tests/vectors/sae.txt` (made by an independent reference: plain
/// Python integers for the curve, hashlib/hmac for the rest, see `gen_sae.py`).
fn vector(name: &str) -> Vec<u8> {
    let text = include_str!("../../tests/vectors/sae.txt");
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

fn station(password: &[u8]) -> Sae {
    Sae::new(
        password,
        mac("sta"),
        mac("ap"),
        &vector("random_sta").try_into().unwrap(),
    )
    .unwrap()
}

fn access_point(password: &[u8]) -> Sae {
    Sae::new(
        password,
        mac("ap"),
        mac("sta"),
        &vector("random_ap").try_into().unwrap(),
    )
    .unwrap()
}

#[test]
fn the_recorded_exchange_gives_the_same_frames_and_key() {
    let password = vector("password");
    let pwe = password_element(&password, &mac("sta"), &mac("ap")).unwrap();
    assert_eq!(coordinates(&pwe).unwrap().to_vec(), vector("pwe"));
    let mut sta = station(&password);
    assert_eq!(sta.commit(None), vector("commit_sta"));
    let confirm = sta.receive(1, 0, &vector("commit_ap")).unwrap();
    assert_eq!(
        confirm,
        SaeStep::Send {
            transaction: 2,
            body: vector("confirm_sta")
        }
    );
    match sta.receive(2, 0, &vector("confirm_ap")).unwrap() {
        SaeStep::Done { pmk, pmkid } => {
            assert_eq!(pmk.expose().to_vec(), vector("pmk"));
            assert_eq!(pmkid.to_vec(), vector("pmkid"));
        }
        other => panic!("{other:?}"),
    }
    assert!(!format!("{sta:?}").contains("pmk"));
}

#[test]
fn both_sides_agree_and_a_wrong_password_fails_at_the_confirm() {
    let (mut sta, mut ap) = (station(b"right horse"), access_point(b"right horse"));
    let SaeStep::Send {
        body: sta_confirm, ..
    } = sta.receive(1, 0, &ap.commit(None)).unwrap()
    else {
        panic!()
    };
    let SaeStep::Send {
        body: ap_confirm, ..
    } = ap.receive(1, 0, &sta.commit(None)).unwrap()
    else {
        panic!()
    };
    let (SaeStep::Done { pmk: a, .. }, SaeStep::Done { pmk: b, .. }) = (
        sta.receive(2, 0, &ap_confirm).unwrap(),
        ap.receive(2, 0, &sta_confirm).unwrap(),
    ) else {
        panic!()
    };
    assert_eq!(a.expose(), b.expose());

    let (mut sta, mut ap) = (station(b"right horse"), access_point(b"wrong horse"));
    sta.receive(1, 0, &ap.commit(None)).unwrap();
    let SaeStep::Send {
        body: ap_confirm, ..
    } = ap.receive(1, 0, &sta.commit(None)).unwrap()
    else {
        panic!()
    };
    assert_eq!(sta.receive(2, 0, &ap_confirm), Err(WpaError::SaeConfirm));
}

#[test]
fn anti_clogging_token_is_echoed_in_a_new_commit() {
    let mut sta = station(b"right horse");
    let mut request = GROUP.to_le_bytes().to_vec();
    request.extend_from_slice(&[7; 32]);
    let SaeStep::Send {
        transaction: 1,
        body,
    } = sta.receive(1, STATUS_TOKEN_REQUIRED, &request).unwrap()
    else {
        panic!()
    };
    assert_eq!(body[2..34], [7; 32]);
    assert_eq!(body.len(), 98 + 32);
    assert_eq!(body[34..], sta.commit(None)[2..]);
    assert_eq!(
        sta.receive(1, STATUS_TOKEN_REQUIRED, &GROUP.to_le_bytes()),
        Err(WpaError::BadSae)
    );
}

#[test]
fn hostile_commits_and_frames_out_of_order_are_refused() {
    let good = access_point(b"right horse").commit(None);
    let mut sta = station(b"right horse");
    // our own commit reflected, another group, cut, scalar 0/1/order, a point off the curve
    let mut cases = vec![sta.commit(None), good[..97].to_vec()];
    let mut t = good.clone();
    t[0] = 20;
    cases.push(t);
    for scalar in [
        [0u8; 32],
        {
            let mut one = [0u8; 32];
            one[31] = 1;
            one
        },
        [0xff; 32],
    ] {
        let mut t = good.clone();
        t[2..34].copy_from_slice(&scalar);
        cases.push(t);
    }
    let mut t = good.clone();
    t[97] ^= 1;
    cases.push(t);
    for c in cases {
        assert_eq!(sta.receive(1, 0, &c), Err(WpaError::BadSae));
    }
    assert_eq!(
        sta.receive(2, 0, &[0; 34]),
        Err(WpaError::Unexpected),
        "confirm before commit"
    );
    assert_eq!(
        sta.receive(1, 1, &good),
        Err(WpaError::BadSae),
        "refused by the access point"
    );
    sta.receive(1, 0, &good).unwrap();
    assert_eq!(
        sta.receive(1, 0, &good),
        Err(WpaError::Unexpected),
        "second commit"
    );
    assert_eq!(sta.receive(2, 0, &[0; 10]), Err(WpaError::BadSae));
    assert_eq!(
        Sae::new(b"", [1; 6], [2; 6], &[9; 64]).err(),
        Some(WpaError::BadPassphrase)
    );
    assert_eq!(
        Sae::new(b"x", [1; 6], [2; 6], &[0; 64]).err(),
        Some(WpaError::BadSae)
    );
}
