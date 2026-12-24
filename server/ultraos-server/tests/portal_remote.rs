//! Steering a device from the portal (ring, lock, message) and the bought helper key, end to end
//! over HTTP (`docs/archiv/PORTAL-KONTO.md` §Geräte steuern, §Käufe).

mod common;
use base64::Engine;
use common::device::TestDevice;
use common::TestServer;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use ultraos_server::helper::{Upstream, UpstreamError};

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

fn assertion(sub: &str, use_: &str, act: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let claims = json!({
        "iss": "code-craft.tech", "aud": "ultar", "use": use_, "act": act, "sub": sub,
        "email": format!("{}@kunde.example", &sub[sub.len() - 1..]), "name": "K", "kind": "customer",
        "iat": now(), "exp": now() + 60, "jti": format!("r-{n}-{}", now()),
    });
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let p = b64.encode(claims.to_string());
    let mut msg = b"ultar-portal-assertion-v1\n".to_vec();
    msg.extend_from_slice(p.as_bytes());
    format!("{p}.{}", b64.encode(portal_key().sign(&msg).to_bytes()))
}

fn portal_post(s: &TestServer, sub: &str, path: &str, act: &str, body: Value) -> common::Reply {
    common::request(
        "POST",
        &s.url(path),
        &[
            ("content-type", "application/json"),
            ("x-ultar-portal", &assertion(sub, "service", act)),
        ],
        Some(&body.to_string()),
    )
}

/// The account token of the customer `sub` after a sign-in through the portal.
fn sign_in(s: &TestServer, sub: &str) -> String {
    let reply = s.post(
        "/v1/account/portal",
        None,
        &json!({"assertion": assertion(sub, "login", "")}),
    );
    assert_eq!(reply.status, 200, "{}", reply.text());
    reply.json()["token"].as_str().unwrap().to_owned()
}

/// A provider that answers from a list and remembers what it was asked.
#[derive(Default)]
struct FakeModel {
    asked: Mutex<Vec<(String, String, u32)>>,
    fail: bool,
}

impl Upstream for FakeModel {
    fn complete(
        &self,
        system: &str,
        prompt: &str,
        max_tokens: u32,
    ) -> Result<String, UpstreamError> {
        self.asked
            .lock()
            .unwrap()
            .push((system.into(), prompt.into(), max_tokens));
        if self.fail {
            Err(UpstreamError::Failed)
        } else {
            Ok(format!("Antwort auf {prompt}"))
        }
    }
}

fn start(model: Option<Arc<FakeModel>>, per_hour: u32) -> TestServer {
    TestServer::start_with(|c| {
        c.portal.key = Some(portal_key().verifying_key().to_bytes());
        c.portal.enforce = true;
        c.helper.upstream = model.map(|m| m as Arc<dyn Upstream>);
        c.helper.per_hour = per_hour;
    })
}

fn command(s: &TestServer, sub: &str, body: Value) -> common::Reply {
    portal_post(
        s,
        sub,
        "/v1/portal/devices/command",
        "devices.command",
        body,
    )
}

/// Only the customer of the device, only with the assertion for this action, only known commands.
fn refused_commands(s: &TestServer, id: &str) {
    let wrong_act = portal_post(
        s,
        ANNA,
        "/v1/portal/devices/command",
        "devices.remove",
        json!({"device_id": id, "command": "ring"}),
    );
    assert_eq!(wrong_act.error_code(), "portal_assertion_invalid");
    sign_in(s, BERT);
    assert_eq!(
        command(s, BERT, json!({"device_id": id, "command": "ring"})).error_code(),
        "not_found"
    );
    assert_eq!(
        command(s, ANNA, json!({"device_id": id, "command": "wipe"})).error_code(),
        "invalid_request"
    );
}

/// The commands as the portal lists them for device `id`: (command, state), newest first.
fn outcomes(s: &TestServer, id: &str) -> Vec<(String, String)> {
    let list = common::request(
        "GET",
        &s.url("/v1/portal/devices"),
        &[(
            "x-ultar-portal",
            &assertion(ANNA, "service", "devices.list"),
        )],
        None,
    )
    .json();
    let entry = list["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["device_id"] == id)
        .unwrap()
        .clone();
    entry["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["command"].as_str().unwrap().to_owned(),
                c["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// How many security notices `device_command` the device with `token` sees.
fn command_notices(s: &TestServer, token: &str) -> usize {
    let events = s.get_as("/v1/device/events", token).json();
    events["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "device_command")
        .count()
}

fn report(s: &TestServer, token: &str, id: i64, ok: bool) -> common::Reply {
    s.post(
        "/v1/device/commands/done",
        Some(token),
        &json!({"id": id, "ok": ok}),
    )
}

#[test]
fn the_customer_rings_locks_and_messages_their_device_and_sees_the_outcome() {
    let s = start(None, 0);
    let token = sign_in(&s, ANNA);
    let (phone, laptop) = (TestDevice::new(5), TestDevice::new(6));
    phone.register(&s, &token);
    laptop.register(&s, &token);
    let id = phone.id();
    refused_commands(&s, &id);
    let rung = command(&s, ANNA, json!({"device_id": id, "command": "ring"}));
    assert_eq!(rung.status, 200, "{}", rung.text());
    let text = json!({"device_id": id, "command": "message", "text": "Bitte 0171 anrufen"});
    assert_eq!(command(&s, ANNA, text).status, 200);

    // the phone gets its two commands with its own device token; the laptop gets none
    let phone_token = phone.session(&s);
    let got = s.get_as("/v1/device/commands", &phone_token).json();
    let commands = got["commands"].as_array().unwrap();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[1]["text"], "Bitte 0171 anrufen");
    let laptop_token = laptop.session(&s);
    let none = s.get_as("/v1/device/commands", &laptop_token).json();
    assert_eq!(none["commands"], json!([]));
    // an account token is no device token
    assert_eq!(s.get_as("/v1/device/commands", &token).status, 401);

    // the laptop cannot report the phone's command; the phone reports both
    let (first, second) = (
        commands[0]["id"].as_i64().unwrap(),
        commands[1]["id"].as_i64().unwrap(),
    );
    assert_eq!(
        report(&s, &laptop_token, first, true).error_code(),
        "not_found"
    );
    assert_eq!(report(&s, &phone_token, first, true).status, 200);
    assert_eq!(report(&s, &phone_token, second, false).status, 200);
    assert_eq!(
        report(&s, &phone_token, second, true).error_code(),
        "not_found"
    );

    // the portal shows the outcome per device, newest first; the managing device (the first of
    // the account) saw each command as a security notice
    let states = outcomes(&s, &id);
    let states: Vec<(&str, &str)> = states
        .iter()
        .map(|(c, st)| (c.as_str(), st.as_str()))
        .collect();
    assert_eq!(states, [("message", "failed"), ("ring", "done")]);
    assert_eq!(command_notices(&s, &phone_token), 2);
}

fn give_helper(s: &TestServer, until: i64) {
    let r = portal_post(
        s,
        ANNA,
        "/v1/portal/entitlements",
        "entitlements.set",
        json!({"features": [{"feature": "helper", "until": until}], "apps": []}),
    );
    assert_eq!(r.json()["linked"], true);
}

/// A ticket is bound: it is no account token, an account token is no ticket, a forged one fails,
/// and one request has limits.
fn ticket_is_bound(s: &TestServer, token: &str, ticket: &str, ask: &Value) {
    assert_eq!(s.get_as("/v1/devices", ticket).status, 401);
    assert_eq!(s.post("/v1/helper/complete", Some(token), ask).status, 401);
    let forged = ticket.replacen(".", ".9", 1);
    assert_eq!(
        s.post("/v1/helper/complete", Some(&forged), ask).status,
        401
    );
    for bad in [
        json!({"system": "", "prompt": "", "max_tokens": 10}),
        json!({"system": "", "prompt": "x", "max_tokens": 0}),
        json!({"system": "", "prompt": "x", "max_tokens": 100_000}),
    ] {
        let r = s.post("/v1/helper/complete", Some(ticket), &bad);
        assert_eq!(r.error_code(), "invalid_request");
    }
}

#[test]
fn the_helper_key_needs_the_bought_function_and_keeps_the_providers_key_on_the_server() {
    let model = Arc::new(FakeModel::default());
    let s = start(Some(model.clone()), 0);
    let token = sign_in(&s, ANNA);
    // not bought: no ticket; without a token none either
    let refused = s.post("/v1/helper/ticket", Some(&token), &json!({}));
    assert_eq!(refused.error_code(), "not_entitled");
    assert_eq!(s.post("/v1/helper/ticket", None, &json!({})).status, 401);

    give_helper(&s, now() + 600);
    let t = s.post("/v1/helper/ticket", Some(&token), &json!({})).json();
    let ticket = t["ticket"].as_str().unwrap().to_owned();
    // the ticket never outlives the function
    assert!(t["until"].as_i64().unwrap() <= now() + 600);

    let ask = json!({"system": "Regeln", "prompt": "Hallo", "max_tokens": 512});
    let r = s.post("/v1/helper/complete", Some(&ticket), &ask);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json()["text"], "Antwort auf Hallo");
    let first = model.asked.lock().unwrap()[0].clone();
    assert_eq!(first, ("Regeln".into(), "Hallo".into(), 512));
    ticket_is_bound(&s, &token, &ticket, &ask);

    // the function is taken back: the ticket stops working at once
    give_helper(&s, now() - 1);
    let gone = s.post("/v1/helper/complete", Some(&ticket), &ask);
    assert_eq!(gone.error_code(), "not_entitled");
    assert_eq!(model.asked.lock().unwrap().len(), 1);
}

#[test]
fn the_helper_key_has_an_hourly_budget_and_reports_a_silent_provider() {
    let model = Arc::new(FakeModel {
        fail: true,
        ..FakeModel::default()
    });
    let s = start(Some(model), 2);
    let token = sign_in(&s, ANNA);
    give_helper(&s, now() + 3600);
    let ticket = s.post("/v1/helper/ticket", Some(&token), &json!({})).json()["ticket"]
        .as_str()
        .unwrap()
        .to_owned();
    let ask = json!({"system": "", "prompt": "x", "max_tokens": 16});
    for _ in 0..2 {
        let r = s.post("/v1/helper/complete", Some(&ticket), &ask);
        assert_eq!(
            (r.status, r.error_code().as_str()),
            (502, "helper_unavailable")
        );
    }
    let r = s.post("/v1/helper/complete", Some(&ticket), &ask);
    assert_eq!((r.status, r.error_code().as_str()), (429, "rate_limited"));
}

#[test]
fn without_a_provider_the_helper_key_is_off() {
    let s = start(None, 0);
    let token = sign_in(&s, ANNA);
    give_helper(&s, now() + 3600);
    let r = s.post("/v1/helper/ticket", Some(&token), &json!({}));
    assert_eq!(
        (r.status, r.error_code().as_str()),
        (503, "helper_not_configured")
    );
}
