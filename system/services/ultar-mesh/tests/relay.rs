//! Devices in different networks: they meet through a relay that follows the server's
//! rules, pair with a code and carry a file through it. The relay enters a mesh key only
//! with the binding of a device key of the account (`docs/archiv/DEVICE-IDENTITY.md` §4.1).
mod common;
use common::net::{dev, dir, linked, paired, until};
use ed25519_dalek::{Signer, SigningKey};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, SendOutcome};
use ultar_cloud::identity::{mesh_binding_line, mesh_binding_message};
use ultar_mesh::node::Effect;
use ultar_mesh::relay::{Relay, State};

mod stand_in {
    //! A relay that follows the server's rules: frames go to the device whose key the
    //! sender names, with the sender's key put in its place; a wrong token is refused, and
    //! so is a mesh key without the binding of one of the account's device keys.
    use std::collections::HashMap;
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tungstenite::Message;
    use ultar_mesh::binding::Binding;

    type Table = Arc<Mutex<HashMap<String, mpsc::Sender<Message>>>>;

    /// The relay's address, the device keys of the account and the logins it saw.
    #[derive(Clone)]
    pub struct StandIn {
        pub url: String,
        pub logins: Arc<AtomicUsize>,
        devices: Arc<Vec<[u8; 32]>>,
    }

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// The refusal for this login (`None`: it is let in).
    fn refusal(relay: &StandIn, login: &serde_json::Value) -> Option<&'static str> {
        if login["token"] != "good" {
            return Some(r#"{"typ":"fehler","text":"anmeldung"}"#);
        }
        let Some(line) = login["beglaubigung"].as_str() else {
            return Some(r#"{"typ":"fehler","text":"beglaubigung","code":"binding_required"}"#);
        };
        let own = unhex(login["pk"].as_str().unwrap_or(""));
        let vouched = Binding::parse(line).is_some_and(|b| {
            b.valid_for(&own, ultar_mesh::binding::now()) && relay.devices.contains(&b.device)
        });
        (!vouched).then_some(r#"{"typ":"fehler","text":"beglaubigung","code":"binding_invalid"}"#)
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn announce(table: &Table) {
        let table = table.lock().unwrap();
        let list: Vec<_> = table
            .keys()
            .map(|pk| serde_json::json!({ "pk": pk }))
            .collect();
        let text = serde_json::json!({ "typ": "geraete", "liste": list }).to_string();
        for tx in table.values() {
            let _ = tx.send(Message::Text(text.clone()));
        }
    }

    fn forward(table: &Table, own: &str, mut frame: Vec<u8>) -> Option<Message> {
        let target = hex(&frame[1..33]);
        let raw: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&own[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let back = frame.clone();
        frame[1..33].copy_from_slice(&raw);
        let sent = table
            .lock()
            .unwrap()
            .get(&target)
            .is_some_and(|tx| tx.send(Message::Binary(frame)).is_ok());
        (!sent).then(|| {
            let mut unreachable = back[..41].to_vec();
            unreachable[0] = 4;
            Message::Binary(unreachable)
        })
    }

    fn client(relay: StandIn, table: Table, stream: TcpStream) {
        let Ok(mut socket) = tungstenite::accept(stream) else {
            return;
        };
        let Ok(Message::Text(login)) = socket.read() else {
            return;
        };
        relay.logins.fetch_add(1, Ordering::SeqCst);
        let login: serde_json::Value = serde_json::from_str(&login).unwrap();
        if let Some(refusal) = refusal(&relay, &login) {
            let _ = socket.send(Message::Text(refusal.into()));
            return;
        }
        let own = login["pk"].as_str().unwrap().to_owned();
        let (tx, rx) = mpsc::channel();
        tx.send(Message::Text(r#"{"typ":"bereit"}"#.into()))
            .unwrap();
        table.lock().unwrap().insert(own.clone(), tx);
        announce(&table);
        socket
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        loop {
            for message in rx.try_iter() {
                if socket.send(message).is_err() {
                    break;
                }
            }
            match socket.read() {
                Ok(Message::Binary(frame)) if frame.len() >= 41 => {
                    if let Some(answer) = forward(&table, &own, frame) {
                        let _ = socket.send(answer);
                    }
                }
                Ok(Message::Close(_)) => break,
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => break,
                _ => {}
            }
        }
        table.lock().unwrap().remove(&own);
        announce(&table);
    }

    /// Starts the relay of an account with these device keys.
    pub fn start(devices: Vec<[u8; 32]>) -> StandIn {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let relay = StandIn {
            url: format!("ws://{}/v1/verbund/relais", listener.local_addr().unwrap()),
            logins: Arc::default(),
            devices: Arc::new(devices),
        };
        let table = Table::default();
        let served = relay.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (relay, table) = (served.clone(), table.clone());
                std::thread::spawn(move || client(relay, table, stream));
            }
        });
        relay
    }
}

/// The device key with this seed (public).
fn device_key(seed: u8) -> [u8; 32] {
    SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .to_bytes()
}

/// Writes the binding file the account service would write: the device key with `seed`
/// vouches for `mesh_key` (signed with the signing side's own layout).
fn bind(dir: &Path, name: &str, seed: u8, mesh_key: &[u8]) -> PathBuf {
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let until = ultar_mesh::binding::now() + 30 * 24 * 60 * 60;
    let message = mesh_binding_message(&public, mesh_key.try_into().unwrap(), until);
    let line = mesh_binding_line(&public, until, &device.sign(&message).to_bytes());
    let file = dir.join(format!("{name}.binding"));
    std::fs::write(&file, line).unwrap();
    file
}

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn login(url: &str, token: &str, name: &str, binding: Option<PathBuf>) -> ultar_mesh::relay::Login {
    ultar_mesh::relay::Login {
        url: url.to_owned(),
        token: token.to_owned(),
        token_file: None,
        binding_file: binding,
        name: name.to_owned(),
        kind: "desktop".to_owned(),
    }
}

/// The phone sends a file to the PC it is paired with, through whatever links them.
fn hand_over(d: &Path, phone: &mut common::net::Dev, pc: &mut common::net::Dev) {
    let pc_id = pc.rt.node.id().to_owned();
    let content: Vec<u8> = (0..400_000u32).map(|i| (i % 241) as u8).collect();
    let source = d.join("far.bin");
    std::fs::write(&source, &content).unwrap();
    let (outcome, effects) =
        phone
            .rt
            .node
            .send_file(&pc_id, source.to_str().unwrap(), Instant::now());
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    phone.rt.apply(effects);
    until(&mut [&mut *phone, &mut *pc], "asked", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Incoming(_)))
    });
    let offer = pc.host.iter().find_map(|e| match e {
        Effect::Incoming(i) => Some(i.offer),
        _ => None,
    });
    let (_, effects) = pc.rt.node.answer(offer.unwrap(), true, Instant::now());
    let left = pc.rt.apply(effects);
    pc.host.extend(left);
    until(&mut [&mut *phone, &mut *pc], "arrived", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Open { .. }))
    });
    assert_eq!(
        std::fs::read(d.join("inbox-pc").join("far.bin")).unwrap(),
        content
    );
}

#[test]
fn devices_in_different_networks_meet_through_the_relay_and_hand_a_file_over() {
    let d = dir("relay");
    let relay = stand_in::start(vec![device_key(1), device_key(2)]);
    let url = relay.url.clone();
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    let mut stranger = dev(&d, "stranger", DeviceKind::Desktop, None);
    let mut thief = dev(&d, "thief", DeviceKind::Desktop, None);
    let bound = [
        bind(&d, "phone", 1, &phone.keys.public),
        bind(&d, "pc", 2, &pc.keys.public),
        bind(&d, "stranger", 3, &stranger.keys.public),
        // The relay token was taken; the thief's own device key is not one of the account.
        bind(&d, "thief", 4, &thief.keys.public),
    ];
    let [for_phone, for_pc, for_stranger, for_thief] = bound.map(Some);
    phone.net.use_relay(login(&url, "good", "phone", for_phone));
    pc.net.use_relay(login(&url, "good", "pc", for_pc));
    stranger
        .net
        .use_relay(login(&url, "stolen", "stranger", for_stranger));
    thief.net.use_relay(login(&url, "good", "thief", for_thief));
    // Nobody knows anybody's address: the relay is the only way.
    until(
        &mut [&mut phone, &mut pc, &mut stranger, &mut thief],
        "met",
        |d| linked(d[0], d[1]) && linked(d[1], d[0]),
    );
    assert_eq!(phone.net.relay_state(), Some(State::Online));
    wait_for("refusals", || {
        stranger.net.relay_state() == Some(State::TokenRefused)
            && thief.net.relay_state() == Some(State::BindingRefused)
    });
    assert!(
        stranger.rt.node.state().peers.is_empty(),
        "a wrong token meets nobody"
    );
    assert!(
        thief.rt.node.state().peers.is_empty(),
        "the token without a device key of the account meets nobody"
    );
    // Met is not trusted: the code is still needed.
    assert!(!paired(&phone, &pc));
    let code = pc.rt.node.pair_begin(Instant::now()).code;
    let pc_id = pc.rt.node.id().to_owned();
    let (_, effects) = phone.rt.node.pair_join(&pc_id, &code);
    phone.rt.apply(effects);
    until(&mut [&mut phone, &mut pc], "paired", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });

    hand_over(&d, &mut phone, &mut pc);
    std::fs::remove_dir_all(d).unwrap();
}

fn relay_of(url: &str, binding: Option<PathBuf>, key: &[u8]) -> std::sync::Arc<Relay> {
    let (incoming, _arriving) = std::sync::mpsc::channel();
    Relay::start(login(url, "good", "pc", binding), key.to_vec(), incoming)
}

#[test]
fn without_a_binding_the_device_does_not_sign_in_and_says_why() {
    let d = dir("relay-unbound");
    let relay = stand_in::start(vec![device_key(1)]);
    let key = [7u8; 32];
    let file = d.join("mesh.binding");
    let none = relay_of(&relay.url, None, &key);
    let missing = relay_of(&relay.url, Some(file.clone()), &key);
    // A binding for another mesh key is none for this one.
    let other = relay_of(&relay.url, Some(bind(&d, "other", 1, &[8; 32])), &key);
    wait_for("the reason", || {
        [&none, &missing, &other]
            .iter()
            .all(|r| r.state() == State::NoBinding)
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(relay.logins.load(Ordering::SeqCst), 0, "nothing was sent");
    // The account service writes the binding after sign-in: the relay follows by itself.
    std::fs::rename(bind(&d, "late", 1, &key), &file).unwrap();
    wait_for("signed in", || missing.state() == State::Online);
    assert_eq!(relay.logins.load(Ordering::SeqCst), 1);
    assert_eq!(none.state(), State::NoBinding);
    for r in [none, missing, other] {
        r.stop();
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_refused_binding_is_not_tried_again_until_it_changes() {
    let d = dir("relay-refused");
    let relay = stand_in::start(vec![device_key(1)]);
    let key = [7u8; 32];
    // A device key the account does not know (removed device, or a taken token).
    let file = bind(&d, "mesh", 9, &key);
    let client = relay_of(&relay.url, Some(file.clone()), &key);
    wait_for("refused", || client.state() == State::BindingRefused);
    // The plain pauses (1 s, 2 s, …) would have asked again by now.
    std::thread::sleep(Duration::from_millis(4500));
    assert_eq!(relay.logins.load(Ordering::SeqCst), 1, "asked once");
    assert_eq!(client.state(), State::BindingRefused);
    // A new binding (the device was added to the account again) is presented at once.
    std::fs::rename(bind(&d, "fresh", 1, &key), &file).unwrap();
    wait_for("signed in", || client.state() == State::Online);
    assert_eq!(relay.logins.load(Ordering::SeqCst), 2);
    client.stop();
    std::fs::remove_dir_all(d).unwrap();
}
