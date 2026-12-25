//! Ending sessions (OFFEN-PLAN 7.9): one call ends every token of the account – also of an account
//! that has no password here –, the devices come back with their keys, other accounts notice nothing.

mod common;
use common::device::TestDevice;
use common::TestServer;
use serde_json::json;

const END: &str = "/v1/account/sessions/end";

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
