//! The relay enters a mesh key only with a binding by a device key that is active in the
//! account of the token (`docs/archiv/DEVICE-IDENTITY.md` §4.1): a relay token alone enters nothing.

mod common;
use common::device::{next_json, runtime, TestDevice};
use common::TestServer;
use futures_util::SinkExt;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

fn pk(byte: u8) -> String {
    format!("{byte:02x}").repeat(32)
}

/// Mesh keys entered at the server, with account and vouching device.
fn entries(s: &TestServer) -> Vec<(String, i64, String)> {
    let conn = s.state.db.lock();
    let mut stmt = conn
        .prepare("SELECT pk, account_id, geraet FROM verbund_geraete ORDER BY pk")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

fn enter(s: &TestServer, token: &str, pk: &str, binding: Option<&str>) -> (u16, String) {
    let mut body = json!({"pk": pk, "name": "pc", "ausgabe": "laptop"});
    if let Some(binding) = binding {
        body["beglaubigung"] = json!(binding);
    }
    let reply = s.post("/v1/verbund/geraet", Some(token), &body);
    let error = reply.json()["error"].as_str().unwrap_or("").to_string();
    (reply.status, error)
}

/// The relay's first answer to a login with these fields.
fn relay_login(s: &TestServer, token: &str, pk: &str, binding: Option<&str>) -> Value {
    let mut hello = json!({"token": token, "pk": pk, "name": "pc", "ausgabe": "laptop",
        "rolle": "dienst"});
    if let Some(binding) = binding {
        hello["beglaubigung"] = json!(binding);
    }
    let url = format!("ws://{}/v1/verbund/relais", s.addr);
    runtime().block_on(async {
        let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        ws.send(Message::Text(hello.to_string())).await.unwrap();
        next_json(&mut ws).await
    })
}

fn refused(code: &str) -> (u16, String) {
    (403, code.to_string())
}

#[test]
fn a_bound_mesh_key_is_entered_for_the_account_of_its_device() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let device = TestDevice::new(1);
    device.register(&s, &anna);
    let token = device.session(&s);
    // With the device token (what the mesh service holds) and with the account token.
    assert_eq!(
        enter(&s, &token, &pk(0xa1), Some(&device.mesh_binding(&pk(0xa1)))).0,
        200
    );
    assert_eq!(
        enter(&s, &anna, &pk(0xa2), Some(&device.mesh_binding(&pk(0xa2)))).0,
        200
    );
    let ready = relay_login(&s, &token, &pk(0xa3), Some(&device.mesh_binding(&pk(0xa3))));
    assert_eq!(ready["typ"], "bereit", "{ready}");
    let expected: Vec<_> = [0xa1, 0xa2, 0xa3]
        .iter()
        .map(|b| (pk(*b), 1, device.id()))
        .collect();
    assert_eq!(entries(&s), expected);
}

/// A login that must be refused: what it is, token, binding and the expected code.
type Case<'a> = (&'a str, &'a str, Option<&'a str>, &'a str);

/// Every case is refused over HTTP and at the relay, and nothing is entered.
fn assert_refused(s: &TestServer, key: &str, cases: &[Case<'_>]) {
    for (what, token, binding, code) in cases {
        assert_eq!(enter(s, token, key, *binding), refused(code), "{what}");
        let answer = relay_login(s, token, key, *binding);
        assert_eq!(
            (answer["typ"].as_str(), answer["code"].as_str()),
            (Some("fehler"), Some(*code)),
            "{what}: {answer}"
        );
    }
    assert_eq!(entries(s), Vec::new(), "nothing was entered");
    let left = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while s.get("/v1/verbund/statistik").json()["verbindungen"] != 0 {
        assert!(std::time::Instant::now() < left, "the connection stays");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_missing_cut_or_changed_binding_enters_nothing() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let own = TestDevice::new(1);
    own.register(&s, &anna);
    let token = own.session(&s);
    let key = pk(0xa1);
    let good = own.mesh_binding(&key);
    let cut = &good[..good.len() - 3];
    let label = good.replacen("ultar-device-mesh-v2", "ultar-device-mesh-v1", 1);
    let mut flipped = good.clone().into_bytes();
    let last = flipped.len() - 1;
    flipped[last] = if flipped[last] == b'A' { b'B' } else { b'A' };
    let flipped = String::from_utf8(flipped).unwrap();
    let long = "x".repeat(5000);
    let other_key = own.mesh_binding(&pk(0xa2));
    let cases: [Case<'_>; 7] = [
        ("missing", &token, None, "binding_required"),
        ("empty", &token, Some(""), "binding_required"),
        ("cut", &token, Some(cut), "binding_invalid"),
        ("another label", &token, Some(&label), "binding_invalid"),
        (
            "a changed signature",
            &token,
            Some(&flipped),
            "binding_invalid",
        ),
        ("too long", &token, Some(&long), "binding_invalid"),
        (
            "for another mesh key",
            &token,
            Some(&other_key),
            "binding_invalid",
        ),
    ];
    assert_refused(&s, &key, &cases);
}

#[test]
fn a_binding_by_a_device_key_that_is_not_the_accounts_enters_nothing() {
    let s = TestServer::start();
    let (anna, bert) = (s.register("anna"), s.register("bert"));
    let (own, second, foreign, unknown) = (
        TestDevice::new(1),
        TestDevice::new(2),
        TestDevice::new(3),
        TestDevice::new(4),
    );
    own.register(&s, &anna);
    second.register(&s, &anna);
    foreign.register(&s, &bert);
    let token = own.session(&s);
    let key = pk(0xa1);
    let by = |device: &TestDevice| device.mesh_binding(&key);
    let (good, of_bert, of_nobody, of_second) = (by(&own), by(&foreign), by(&unknown), by(&second));
    let cases: [Case<'_>; 4] = [
        (
            "another account's device",
            &token,
            Some(&of_bert),
            "binding_invalid",
        ),
        (
            "the token of another account",
            &bert,
            Some(&good),
            "binding_invalid",
        ),
        (
            "a device key the server does not know",
            &token,
            Some(&of_nobody),
            "binding_invalid",
        ),
        (
            "not the device of the token",
            &token,
            Some(&of_second),
            "binding_invalid",
        ),
    ];
    assert_refused(&s, &key, &cases);
    // The account token stands for no single device: any active device of the account vouches.
    assert_eq!(enter(&s, &anna, &key, Some(&of_second)).0, 200);
}

#[test]
fn the_mesh_key_of_a_removed_device_is_refused_and_dropped() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let (phone, pc) = (TestDevice::new(1), TestDevice::new(2));
    phone.register(&s, &anna);
    pc.register(&s, &anna);
    phone.approve(&s, &pc);
    let (phone_key, pc_key) = (pk(0xa1), pk(0xa2));
    let pc_binding = pc.mesh_binding(&pc_key);
    let pc_token = pc.session(&s);
    assert_eq!(enter(&s, &pc_token, &pc_key, Some(&pc_binding)).0, 200);
    let listed = |s: &TestServer| {
        let list = s.get_as("/v1/verbund/geraete", &anna).json();
        list["geraete"].as_array().unwrap().len()
    };
    assert_eq!(listed(&s), 1);

    let phone_token = phone.session(&s);
    let gone = s.post(
        "/v1/device/remove",
        Some(&phone_token),
        &json!({"device_id": pc.id()}),
    );
    assert_eq!(gone.status, 200, "{}", gone.text());
    assert_eq!(listed(&s), 0, "not listed from the moment it is removed");
    // Its token is dead, and its binding no longer counts with the account token either.
    assert_eq!(
        relay_login(&s, &pc_token, &pc_key, Some(&pc_binding))["text"],
        "anmeldung"
    );
    assert_eq!(
        enter(&s, &anna, &pc_key, Some(&pc_binding)),
        refused("binding_invalid")
    );
    assert_eq!(entries(&s).len(), 1, "a refusal changes nothing");
    // The next device that signs in takes the stale entry out.
    let ready = relay_login(
        &s,
        &phone_token,
        &phone_key,
        Some(&phone.mesh_binding(&phone_key)),
    );
    assert_eq!(ready["typ"], "bereit", "{ready}");
    assert_eq!(entries(&s), vec![(phone_key, 1, phone.id())]);
}

#[test]
fn an_entry_nobody_vouches_for_does_not_keep_the_key_from_its_device() {
    let s = TestServer::start();
    let (anna, bert) = (s.register("anna"), s.register("bert"));
    let (dev_a, dev_b) = (TestDevice::new(1), TestDevice::new(2));
    dev_a.register(&s, &anna);
    dev_b.register(&s, &bert);
    let key = pk(0xa1);
    // Entered for bert before bindings existed (or with a stolen token): no device vouches.
    s.state
        .db
        .lock()
        .execute(
            "INSERT INTO verbund_geraete(pk,account_id,name,ausgabe,zuletzt) VALUES(?1,2,'x','pc',0)",
            [&key],
        )
        .unwrap();
    assert_eq!(
        enter(&s, &anna, &key, Some(&dev_a.mesh_binding(&key))).0,
        200
    );
    assert_eq!(entries(&s), vec![(key.clone(), 1, dev_a.id())]);
    // While anna's device is active, the key stays hers even against a valid binding elsewhere.
    assert_eq!(
        enter(&s, &bert, &key, Some(&dev_b.mesh_binding(&key))).0,
        409
    );
    assert_eq!(entries(&s), vec![(key, 1, dev_a.id())]);
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// 6.3b: a binding holds 90 days. An ended one and one further ahead than 90 days and a day
/// enter nothing; the older form without an end counts until 2027-03-21 00:00 UTC only.
#[test]
fn an_ended_or_too_long_binding_enters_nothing() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let own = TestDevice::new(1);
    own.register(&s, &anna);
    let token = own.session(&s);
    let key = pk(0xa1);
    let day = 24 * 60 * 60;
    let ended = own.mesh_binding_until(&key, now() - 1);
    assert_eq!(
        enter(&s, &token, &key, Some(&ended)),
        refused("binding_expired")
    );
    assert_eq!(
        relay_login(&s, &token, &key, Some(&ended))["code"],
        "binding_expired"
    );
    let far = own.mesh_binding_until(&key, now() + 92 * day);
    assert_eq!(
        enter(&s, &token, &key, Some(&far)),
        refused("binding_invalid")
    );
    assert_eq!(entries(&s), Vec::new(), "nothing was entered");
    // counter-check: 90 days are accepted
    let full = own.mesh_binding_until(&key, now() + 90 * day);
    assert_eq!(enter(&s, &token, &key, Some(&full)), (200, String::new()));
    // the older form: by the date of the run
    let v1 = own.mesh_binding_v1(&key);
    let expected = if now() < ultraos_server::mesh_binding::V1_UNTIL {
        (200, String::new())
    } else {
        refused("binding_expired")
    };
    assert_eq!(enter(&s, &token, &key, Some(&v1)), expected);
}

/// 6.3b: an admitted relay connection ends when its binding ends – with the code, so the
/// device signs in again with a renewed one.
#[test]
fn a_relay_connection_ends_with_its_binding() {
    let s = TestServer::start();
    let anna = s.register("anna");
    let own = TestDevice::new(1);
    own.register(&s, &anna);
    let token = own.session(&s);
    let key = pk(0xa1);
    let soon = own.mesh_binding_until(&key, now() + 3);
    let hello = json!({"token": token, "pk": key, "name": "pc", "ausgabe": "laptop",
        "rolle": "dienst", "beglaubigung": soon});
    let url = format!("ws://{}/v1/verbund/relais", s.addr);
    let started = std::time::Instant::now();
    let (first, last) = runtime().block_on(async {
        let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        ws.send(Message::Text(hello.to_string())).await.unwrap();
        let first = next_json(&mut ws).await;
        let mut last = json!({});
        for _ in 0..10 {
            last = next_json(&mut ws).await;
            if last["typ"] == "fehler" || last["closed"] == true {
                break;
            }
        }
        (first, last)
    });
    assert_eq!(first["typ"], "bereit");
    assert_eq!(last["code"], "binding_expired", "{last}");
    let took = started.elapsed();
    assert!(
        took >= std::time::Duration::from_secs(1) && took < std::time::Duration::from_secs(20),
        "{took:?}"
    );
    let left = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while s.get("/v1/verbund/statistik").json()["verbindungen"] != 0 {
        assert!(std::time::Instant::now() < left, "the connection stays");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
