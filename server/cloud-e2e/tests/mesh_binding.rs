//! The mesh key binding end to end: the device client signs it (`DeviceHome::mesh_binding`), the
//! real server checks it when the mesh key is entered at the relay (`docs/archiv/DEVICE-IDENTITY.md`
//! §4.1). Signing and checking side keep the layout in separate crates; this holds them together.

use serde_json::{json, Value};
use ultar_cloud::Client;
use ultar_cloud_e2e::Stack;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn hex(key: &[u8; 32]) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

/// Status and error code of entering `mesh_key` with `binding` under `token`.
fn enter(s: &Stack, token: &str, mesh_key: &[u8; 32], binding: &str) -> (u16, String) {
    let body = json!({"pk": hex(mesh_key), "name": "pc", "ausgabe": "desktop",
        "beglaubigung": binding});
    let sent = ureq::post(&format!("{}/v1/verbund/geraet", s.base()))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(body);
    match sent {
        Ok(reply) => (reply.status(), String::new()),
        Err(ureq::Error::Status(status, reply)) => {
            let body: Value = reply.into_json().unwrap_or_default();
            (status, body["error"].as_str().unwrap_or("").to_string())
        }
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn the_binding_the_device_signs_is_the_one_the_relay_accepts() {
    let s = Stack::start();
    let anna = s.anonymous().register("anna", "password-123").unwrap();
    let bert = s.anonymous().register("bert", "password-123").unwrap();
    let home = s.device_home("pc");
    let mesh_key = [0x5a_u8; 32];
    assert_eq!(
        home.mesh_binding(&mesh_key, now() + 3600).unwrap(),
        None,
        "no device key yet"
    );
    home.register_number(&Client::new(&s.base(), Some(anna.clone())), "pc", None)
        .unwrap();
    // The line as the account service writes it for the mesh service, line feed included.
    let binding = home
        .mesh_binding(&mesh_key, now() + 90 * 24 * 60 * 60)
        .unwrap()
        .unwrap();

    let invalid = (403, "binding_invalid".to_string());
    assert_eq!(
        enter(&s, &anna, &[0x5b; 32], &binding),
        invalid,
        "another mesh key"
    );
    assert_eq!(
        enter(&s, &bert, &mesh_key, &binding),
        invalid,
        "another account"
    );
    assert_eq!(
        enter(&s, &anna, &mesh_key, ""),
        (403, "binding_required".to_string())
    );
    // 6.3b: an ended statement and one further ahead than 90 days (and a day) are refused
    let ended = home.mesh_binding(&mesh_key, now() - 1).unwrap().unwrap();
    assert_eq!(
        enter(&s, &anna, &mesh_key, &ended),
        (403, "binding_expired".to_string())
    );
    let far = home
        .mesh_binding(&mesh_key, now() + 92 * 24 * 60 * 60)
        .unwrap()
        .unwrap();
    assert_eq!(enter(&s, &anna, &mesh_key, &far), invalid, "too far ahead");
    assert_eq!(enter(&s, &anna, &mesh_key, &binding), (200, String::new()));
}
