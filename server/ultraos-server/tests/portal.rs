//! Accounts through the company portal (`docs/PORTAL-KONTO.md`): sign-in with the portal's
//! confirmation, attaching an older account, accounts switched off until linked, and the device
//! list of the portal.

mod common;
use base64::Engine;
use common::device::TestDevice;
use common::{TestServer, SECRET};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};

const ANNA: &str = "0192f0a0-0000-7000-8000-00000000000a";
const BERT: &str = "0192f0a0-0000-7000-8000-00000000000b";

fn portal_key() -> SigningKey {
    SigningKey::from_bytes(&[42u8; 32])
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn sign_with(key: &SigningKey, payload: &Value) -> String {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let p = b64.encode(payload.to_string());
    let mut msg = b"ultar-portal-assertion-v1\n".to_vec();
    msg.extend_from_slice(p.as_bytes());
    format!("{p}.{}", b64.encode(key.sign(&msg).to_bytes()))
}

fn claims(sub: &str, use_: &str, act: &str) -> Value {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    json!({
        "iss": "code-craft.tech", "aud": "ultar", "use": use_, "act": act, "sub": sub,
        "email": format!("{}@kunde.example", &sub[sub.len() - 1..]), "name": "K", "kind": "customer",
        "iat": now(), "exp": now() + 300, "jti": format!("jti-{n}-{}", now()),
    })
}

fn login(sub: &str) -> String {
    sign_with(&portal_key(), &claims(sub, "login", ""))
}

fn service(sub: &str, act: &str) -> String {
    sign_with(&portal_key(), &claims(sub, "service", act))
}

fn start(enforce: bool) -> TestServer {
    TestServer::start_with(|c| {
        c.portal.key = Some(portal_key().verifying_key().to_bytes());
        c.portal.enforce = enforce;
    })
}

/// An account from before the portal, as the old server stored it; its account token.
fn older_account(s: &TestServer, name: &str) -> (i64, String) {
    let hash = ultraos_server::auth::hash_password("password-123").unwrap();
    let conn = s.state.db.lock();
    conn.execute(
        "INSERT INTO accounts(username, pw_hash, created) VALUES(?1, ?2, 0)",
        rusqlite::params![name, hash],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    let token = ultraos_server::auth::issue_token_epoch(&SECRET, id, 86400, 0).unwrap();
    (id, token)
}

fn portal_signin(s: &TestServer, token: Option<&str>, body: Value) -> common::Reply {
    s.post("/v1/account/portal", token, &body)
}

#[test]
fn without_portal_key_nothing_changes() {
    let s = TestServer::start();
    assert_eq!(
        portal_signin(&s, None, json!({"assertion": login(ANNA)})).error_code(),
        "portal_not_configured"
    );
    let token = s.register("anna");
    assert_eq!(s.get_as("/v1/devices", &token).status, 200);
}

#[test]
fn password_sign_in_and_registration_are_closed() {
    let s = start(true);
    let reply = s.post(
        "/v1/account/register",
        None,
        &json!({"username":"neu","password":"password-123"}),
    );
    assert_eq!(
        (reply.status, reply.error_code().as_str()),
        (403, "portal_required")
    );
    older_account(&s, "alt");
    let reply = s.post(
        "/v1/account/login",
        None,
        &json!({"username":"alt","password":"password-123"}),
    );
    assert_eq!(reply.error_code(), "portal_required");
}

#[test]
fn new_customer_gets_an_account_once() {
    let s = start(true);
    let first = portal_signin(&s, None, json!({"assertion": login(BERT)}));
    assert_eq!(first.status, 200, "{}", first.text());
    let v = first.json();
    assert_eq!(
        (v["linked"].as_str(), v["email"].as_str()),
        (Some("created"), Some("b@kunde.example"))
    );
    let again = portal_signin(&s, None, json!({"assertion": login(BERT)})).json();
    assert_eq!(again["linked"], "existing");
    assert_eq!(again["account_id"], v["account_id"]);
    // the token works for everything account-bound
    let token = again["token"].as_str().unwrap();
    assert!(TestDevice::new(7).number(&s, token).starts_with("UOS-"));
    // no password sign-in for a portal account, no password change either
    let reply = s.post(
        "/v1/account/password",
        Some(token),
        &json!({"old_password":"x","new_password":"password-456"}),
    );
    assert_eq!(reply.error_code(), "portal_required");
}

#[test]
fn a_confirmation_is_accepted_once_and_only_if_genuine() {
    let s = start(true);
    let a = login(ANNA);
    assert_eq!(portal_signin(&s, None, json!({"assertion": a})).status, 200);
    let replay = portal_signin(&s, None, json!({"assertion": a}));
    assert_eq!(
        (replay.status, replay.error_code().as_str()),
        (401, "portal_assertion_invalid")
    );

    let other_key = SigningKey::from_bytes(&[7u8; 32]);
    let forged = sign_with(&other_key, &claims(ANNA, "login", ""));
    let mut staff = claims(ANNA, "login", "");
    staff["kind"] = json!("staff");
    let mut old = claims(ANNA, "login", "");
    old["iat"] = json!(now() - 900);
    old["exp"] = json!(now() - 600);
    let mut long = claims(ANNA, "login", "");
    long["exp"] = json!(now() + 86400);
    let action = service(ANNA, "devices.list");
    for bad in [
        forged,
        sign_with(&portal_key(), &staff),
        sign_with(&portal_key(), &old),
        sign_with(&portal_key(), &long),
        action,
        "kein.token".into(),
    ] {
        assert_eq!(
            portal_signin(&s, None, json!({"assertion": bad})).error_code(),
            "portal_assertion_invalid"
        );
    }
}

#[test]
fn older_account_is_switched_off_until_attached_by_its_token() {
    let s = start(true);
    let (id, old_token) = older_account(&s, "anna");
    let reply = s.get_as("/v1/devices", &old_token);
    assert_eq!(
        (reply.status, reply.error_code().as_str()),
        (403, "portal_required")
    );

    let v = portal_signin(&s, Some(&old_token), json!({"assertion": login(ANNA)})).json();
    assert_eq!(
        (v["linked"].as_str(), v["account_id"].as_i64()),
        (Some("attached"), Some(id))
    );
    // linked: the older token is accepted again, the new one too
    assert_eq!(s.get_as("/v1/devices", &old_token).status, 200);
    assert_eq!(
        s.get_as("/v1/devices", v["token"].as_str().unwrap()).status,
        200
    );
    let email: String = s
        .state
        .db
        .lock()
        .query_row("SELECT email FROM accounts WHERE id=?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(email, "a@kunde.example");
}

#[test]
fn older_account_attached_by_name_and_password_and_never_merged() {
    let s = start(true);
    let (id, _) = older_account(&s, "carla");
    let wrong = portal_signin(
        &s,
        None,
        json!({"assertion": login(ANNA), "username": "carla", "password": "falsch-123"}),
    );
    assert_eq!(wrong.error_code(), "invalid_credentials");
    let v = portal_signin(
        &s,
        None,
        json!({"assertion": login(ANNA), "username": "Carla", "password": "password-123"}),
    )
    .json();
    assert_eq!(
        (v["linked"].as_str(), v["account_id"].as_i64()),
        (Some("attached"), Some(id))
    );

    // another customer cannot take it, and Anna cannot add a second older account
    let (_, _) = older_account(&s, "dora");
    let taken = portal_signin(
        &s,
        None,
        json!({"assertion": login(BERT), "username": "carla", "password": "password-123"}),
    );
    assert_eq!(
        (taken.status, taken.error_code().as_str()),
        (409, "portal_already_linked")
    );
    let second = portal_signin(
        &s,
        None,
        json!({"assertion": login(ANNA), "username": "dora", "password": "password-123"}),
    );
    assert_eq!(second.error_code(), "portal_already_linked");
}

#[test]
fn without_enforcement_older_accounts_keep_working() {
    let s = start(false);
    let (_, old_token) = older_account(&s, "emil");
    assert_eq!(s.get_as("/v1/devices", &old_token).status, 200);
}

#[test]
fn portal_lists_renames_and_removes_the_customers_devices() {
    let s = start(true);
    let header = |act: &str, sub: &str| service(sub, act);
    // a customer without Ultar account yet
    let empty = s.get_with(
        "/v1/portal/devices",
        &[("x-ultar-portal", &header("devices.list", ANNA))],
    );
    assert_eq!(empty.json(), json!({"linked": false, "devices": []}));

    let token = portal_signin(&s, None, json!({"assertion": login(ANNA)})).json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let device = TestDevice::new(3);
    let number = device.number(&s, &token);
    let list = s
        .get_with(
            "/v1/portal/devices",
            &[("x-ultar-portal", &header("devices.list", ANNA))],
        )
        .json();
    assert_eq!(list["linked"], true);
    assert_eq!(list["email"], "a@kunde.example");
    assert_eq!(list["devices"][0]["number"], number);
    let id = list["devices"][0]["device_id"].as_str().unwrap().to_owned();

    // an assertion for another action, or without one, is refused
    let wrong = s.get_with(
        "/v1/portal/devices",
        &[("x-ultar-portal", &header("devices.remove", ANNA))],
    );
    assert_eq!(wrong.error_code(), "portal_assertion_invalid");
    assert_eq!(
        s.get("/v1/portal/devices").error_code(),
        "portal_assertion_invalid"
    );
    // another customer does not see or touch Anna's devices
    let bert = s
        .get_with(
            "/v1/portal/devices",
            &[("x-ultar-portal", &header("devices.list", BERT))],
        )
        .json();
    assert_eq!(bert["devices"], json!([]));

    let post = |path: &str, act: &str, body: Value| {
        common::request(
            "POST",
            &s.url(path),
            &[
                ("content-type", "application/json"),
                ("x-ultar-portal", &header(act, ANNA)),
            ],
            Some(&body.to_string()),
        )
    };
    let renamed = post(
        "/v1/portal/devices/rename",
        "devices.rename",
        json!({"device_id": id, "name": "Wohnzimmer"}),
    );
    assert_eq!(renamed.status, 200, "{}", renamed.text());
    let list = s
        .get_with(
            "/v1/portal/devices",
            &[("x-ultar-portal", &header("devices.list", ANNA))],
        )
        .json();
    assert_eq!(list["devices"][0]["name"], "Wohnzimmer");

    let removed = post(
        "/v1/portal/devices/remove",
        "devices.remove",
        json!({"device_id": id}),
    );
    assert_eq!(removed.json()["removed"], true);
    // the removed device's session ends
    assert_ne!(device.session_reply(&s).status, 200);
}

const WG_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

#[test]
fn vpn_and_calls_need_their_paid_function_vpn_is_off_until_bought() {
    let s = start(true);
    let token = portal_signin(&s, None, json!({"assertion": login(ANNA)})).json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let vpn = s.post("/v1/vpn/peer", Some(&token), &json!({"pubkey": WG_KEY}));
    assert_eq!(
        (vpn.status, vpn.error_code().as_str()),
        (403, "not_entitled")
    );
    assert_eq!(
        s.get_as("/v1/turn-cred", &token).error_code(),
        "not_entitled"
    );

    // bought in the portal: VPN for a month, the helper ran out yesterday, one app for good
    let post = |act: &str, body: Value| {
        common::request(
            "POST",
            &s.url("/v1/portal/entitlements"),
            &[
                ("content-type", "application/json"),
                ("x-ultar-portal", &service(ANNA, act)),
            ],
            Some(&body.to_string()),
        )
    };
    let set = json!({
        "features": [{"feature": "vpn", "until": now() + 30 * 86400}, {"feature": "helper", "until": now() - 86400}],
        "apps": ["km-code-craft.office"],
    });
    assert_eq!(
        post("devices.list", set.clone()).error_code(),
        "portal_assertion_invalid"
    );
    assert_eq!(post("entitlements.set", set).json()["linked"], true);
    assert_eq!(
        s.post("/v1/vpn/peer", Some(&token), &json!({"pubkey": WG_KEY}))
            .status,
        200
    );
    assert_eq!(
        s.get_as("/v1/turn-cred", &token).error_code(),
        "not_entitled",
        "calls not bought"
    );
    let mine = s.get_as("/v1/account/entitlements", &token).json();
    assert_eq!(mine["apps"], json!(["km-code-craft.office"]));
    let features: Vec<&str> = mine["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["feature"].as_str().unwrap())
        .collect();
    assert_eq!(features, ["helper", "vpn"]);
}

#[test]
fn the_sign_in_brings_what_the_customer_bought_before() {
    let s = start(true);
    let mut c = claims(BERT, "login", "");
    c["ent"] = json!({"features": [{"feature": "calls", "until": now() + 3600}], "apps": []});
    let token = portal_signin(&s, None, json!({"assertion": sign_with(&portal_key(), &c)})).json()
        ["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(s.get_as("/v1/turn-cred", &token).status, 200);
    // a customer without Ultar account: nothing to set yet
    let r = common::request(
        "POST",
        &s.url("/v1/portal/entitlements"),
        &[
            ("content-type", "application/json"),
            ("x-ultar-portal", &service(ANNA, "entitlements.set")),
        ],
        Some(&json!({"features": [], "apps": []}).to_string()),
    );
    assert_eq!(r.json()["linked"], false);
}
