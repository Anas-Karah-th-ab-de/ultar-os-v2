//! Ending sessions (OFFEN-PLAN 7.9): one call ends every token of the account – also of an account
//! that has no password here –, the devices come back with their keys, other accounts notice nothing.

mod common;
use common::device::TestDevice;
use common::TestServer;
use serde_json::json;

const END: &str = "/v1/account/sessions/end";
const END_THIS: &str = "/v1/account/session/end";

fn works(s: &TestServer, token: &str) -> bool {
    s.get_as("/v1/account/entitlements", token).status == 200
}

#[test]
fn every_session_ends_at_once_and_the_devices_come_back_with_their_keys() {
    let s = TestServer::start();
    let (anna, ben) = (s.register("anna"), s.register("ben"));
    let login = json!({"username": "anna", "password": "password-123"});
    let second = s.post("/v1/account/login", None, &login).json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let phone = TestDevice::new(1);
    phone.register(&s, &anna);
    let device = phone.session(&s);
    for token in [&anna, &second, &device, &ben] {
        assert!(works(&s, token));
    }
    // without a valid token nothing ends
    assert_eq!(s.post(END, None, &json!({})).status, 401);
    assert_eq!(s.post(END, Some("made.up"), &json!({})).status, 401);
    assert!(works(&s, &anna));

    // the device in hand ends them all; the answer holds no new token
    let reply = s.post(END, Some(&device), &json!({}));
    assert_eq!((reply.status, reply.json()), (200, json!({"ended": true})));
    for token in [&anna, &second, &device] {
        assert!(!works(&s, token));
        assert_eq!(s.post(END, Some(token), &json!({})).status, 401);
    }
    assert!(works(&s, &ben), "another account's sessions stay");

    // the device is still registered and signs in with its key; the password is the same
    assert!(works(&s, &phone.session(&s)));
    assert_eq!(s.post("/v1/account/login", None, &login).status, 200);
}

#[test]
fn the_operator_ends_the_sessions_of_an_account_by_its_name() {
    let s = TestServer::start();
    let token = s.register("anna");
    let end = |name: &str| ultraos_server::sessions::end_by_name(&s.state.db, name).unwrap();
    assert!(!end("nobody"));
    assert!(works(&s, &token));
    assert!(end("anna"));
    assert!(!works(&s, &token));
    let rows: i64 = s
        .state
        .db
        .lock()
        .query_row(
            "SELECT COUNT(*) FROM audit WHERE action = 'sessions.end'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 1);
}

fn sign_in(s: &TestServer, name: &str) -> String {
    let login = json!({"username": name, "password": "password-123"});
    let reply = s.post("/v1/account/login", None, &login).json();
    reply["token"].as_str().unwrap().to_owned()
}

#[test]
fn one_session_ends_and_the_others_of_the_account_go_on() {
    let s = TestServer::start();
    let first = s.register("anna");
    let (second, third) = (sign_in(&s, "anna"), sign_in(&s, "anna"));
    assert_eq!(s.post(END_THIS, None, &json!({})).status, 401);
    let reply = s.post(END_THIS, Some(&second), &json!({}));
    assert_eq!((reply.status, reply.json()), (200, json!({"ended": true})));
    assert!(!works(&s, &second));
    assert_eq!(s.post(END_THIS, Some(&second), &json!({})).status, 401);
    assert!(works(&s, &first) && works(&s, &third));

    // a token in the form of the first server release can be ended as well
    let old = ultraos_server::auth::issue_token(&common::SECRET, 1, 30 * 86400 + 5).unwrap();
    assert!(works(&s, &old));
    assert_eq!(s.post(END_THIS, Some(&old), &json!({})).status, 200);
    assert!(!works(&s, &old) && works(&s, &first));
}

#[test]
fn a_device_ends_its_own_session_and_comes_back_with_its_key() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let phone = TestDevice::new(1);
    phone.register(&s, &anna);
    let (one, two) = (phone.session(&s), phone.session(&s));
    assert_eq!(s.post(END_THIS, Some(&one), &json!({})).status, 200);
    assert!(!works(&s, &one) && !works(&s, &two));
    assert!(works(&s, &anna) && works(&s, &phone.session(&s)));
}

#[test]
fn a_removed_device_takes_the_token_of_its_person_with_it() {
    let s = TestServer::start();
    let (home, lost) = (s.register("anna"), sign_in(&s, "anna"));
    let (pc, laptop) = (TestDevice::new(1), TestDevice::new(2));
    pc.register(&s, &home);
    laptop.register(&s, &lost);
    // the laptop starts again and enters itself once more, as the account service does
    laptop.register(&s, &lost);
    assert!(works(&s, &lost));
    let body = json!({"device_id": laptop.id()});
    let reply = s.post("/v1/device/remove", Some(&pc.session(&s)), &body);
    assert_eq!(reply.status, 200, "{}", reply.text());
    assert!(!works(&s, &lost), "whoever has the laptop is out");
    assert!(works(&s, &home) && works(&s, &pc.session(&s)));
    let kept: i64 = s
        .state
        .db
        .lock()
        .query_row("SELECT COUNT(*) FROM account_tokens", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 2, "one row per device, and never the token itself");
}
