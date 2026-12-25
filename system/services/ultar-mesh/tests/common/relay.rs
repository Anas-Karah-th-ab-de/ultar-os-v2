//! A relay that follows the server's rules: frames go to the device whose key the sender names,
//! with the sender's key put in its place; a wrong token is refused, and so is a mesh key without
//! the binding of one of the account's device keys. A new login with the same key takes the place
//! of the old connection. A connection can go without a word ([`StandIn::cut`]).

use ed25519_dalek::{Signer, SigningKey};
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind::{TimedOut, WouldBlock};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tungstenite::Message;
use ultar_cloud::identity::{mesh_binding_line, mesh_binding_message};
use ultar_mesh::binding::Binding;
use ultar_mesh::relay::Login;

/// The connection of each mesh key: its number and where messages for it go.
type Table = HashMap<String, (usize, mpsc::Sender<Message>)>;

/// The relay's address, the device keys of the account and what it saw.
#[derive(Clone)]
pub struct StandIn {
    pub url: String,
    /// Logins, refused ones too.
    pub logins: Arc<AtomicUsize>,
    /// Words of devices that they are still there.
    pub pings: Arc<AtomicUsize>,
    devices: Arc<Vec<[u8; 32]>>,
    table: Arc<Mutex<Table>>,
    cut: Arc<Mutex<HashSet<usize>>>,
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl StandIn {
    /// The refusal for this login (`None`: it is let in).
    fn refusal(&self, login: &serde_json::Value) -> Option<&'static str> {
        if login["token"] != "good" {
            return Some(r#"{"typ":"fehler","text":"anmeldung"}"#);
        }
        let Some(line) = login["beglaubigung"].as_str() else {
            return Some(r#"{"typ":"fehler","text":"beglaubigung","code":"binding_required"}"#);
        };
        let own = unhex(login["pk"].as_str().unwrap_or(""));
        let vouched = Binding::parse(line).is_some_and(|b| {
            b.valid_for(&own, ultar_mesh::binding::now()) && self.devices.contains(&b.device)
        });
        (!vouched).then_some(r#"{"typ":"fehler","text":"beglaubigung","code":"binding_invalid"}"#)
    }

    fn announce(&self) {
        let table = self.table.lock().unwrap();
        let list: Vec<_> = table
            .keys()
            .map(|pk| serde_json::json!({ "pk": pk }))
            .collect();
        let text = serde_json::json!({ "typ": "geraete", "liste": list }).to_string();
        for (_, tx) in table.values() {
            let _ = tx.send(Message::Text(text.clone()));
        }
    }

    fn forward(&self, own: &str, mut frame: Vec<u8>) -> Option<Message> {
        let target = hex(&frame[1..33]);
        let mut unreachable = frame[..41].to_vec();
        unreachable[0] = 4;
        frame[1..33].copy_from_slice(&unhex(own));
        let table = self.table.lock().unwrap();
        let sent = table
            .get(&target)
            .is_some_and(|(_, tx)| tx.send(Message::Binary(frame)).is_ok());
        (!sent).then_some(Message::Binary(unreachable))
    }

    /// Whether connection `n` is the one of `own`.
    fn is_current(&self, own: &str, n: usize) -> bool {
        let table = self.table.lock().unwrap();
        table.get(own).is_some_and(|(at, _)| *at == n)
    }

    /// The network of the device with this mesh key goes without a word: its connection stands at
    /// the relay, and nothing goes through it any more.
    pub fn cut(&self, key: &[u8]) {
        let table = self.table.lock().unwrap();
        let (n, _) = table[&hex(key)];
        self.cut.lock().unwrap().insert(n);
    }

    fn client(&self, stream: TcpStream) {
        let Ok(mut socket) = tungstenite::accept(stream) else {
            return;
        };
        let Ok(Message::Text(login)) = socket.read() else {
            return;
        };
        let n = self.logins.fetch_add(1, Ordering::SeqCst);
        let login: serde_json::Value = serde_json::from_str(&login).unwrap();
        if let Some(refusal) = self.refusal(&login) {
            let _ = socket.send(Message::Text(refusal.into()));
            return;
        }
        let own = login["pk"].as_str().unwrap().to_owned();
        let (tx, rx) = mpsc::channel();
        tx.send(Message::Text(r#"{"typ":"bereit"}"#.into()))
            .unwrap();
        self.table.lock().unwrap().insert(own.clone(), (n, tx));
        self.announce();
        let short = Some(Duration::from_millis(10));
        socket.get_mut().set_read_timeout(short).unwrap();
        while self.is_current(&own, n) {
            if self.cut.lock().unwrap().contains(&n) {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            for message in rx.try_iter() {
                let _ = socket.send(message);
            }
            match socket.read() {
                Ok(Message::Binary(frame)) if frame.len() >= 41 => {
                    if let Some(answer) = self.forward(&own, frame) {
                        let _ = socket.send(answer);
                    }
                }
                Ok(Message::Ping(_)) => {
                    self.pings.fetch_add(1, Ordering::SeqCst);
                }
                Ok(Message::Close(_)) => break,
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), WouldBlock | TimedOut) => {}
                Err(_) => break,
                _ => {}
            }
        }
        if self.is_current(&own, n) {
            self.table.lock().unwrap().remove(&own);
            self.announce();
        }
    }
}

/// Starts the relay of an account with these device keys.
pub fn start(devices: Vec<[u8; 32]>) -> StandIn {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = StandIn {
        url: format!("ws://{}/v1/verbund/relais", listener.local_addr().unwrap()),
        logins: Arc::default(),
        pings: Arc::default(),
        devices: Arc::new(devices),
        table: Arc::default(),
        cut: Arc::default(),
    };
    let served = relay.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let relay = served.clone();
            std::thread::spawn(move || relay.client(stream));
        }
    });
    relay
}

/// The device key with this seed (public).
pub fn device_key(seed: u8) -> [u8; 32] {
    SigningKey::from_bytes(&[seed; 32])
        .verifying_key()
        .to_bytes()
}

/// Writes the binding file the account service would write: the device key with `seed`
/// vouches for `mesh_key` (signed with the signing side's own layout).
pub fn bind(dir: &Path, name: &str, seed: u8, mesh_key: &[u8]) -> PathBuf {
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let until = ultar_mesh::binding::now() + 30 * 24 * 60 * 60;
    let message = mesh_binding_message(&public, mesh_key.try_into().unwrap(), until);
    let line = mesh_binding_line(&public, until, &device.sign(&message).to_bytes());
    let file = dir.join(format!("{name}.binding"));
    std::fs::write(&file, line).unwrap();
    file
}

pub fn login(url: &str, token: &str, name: &str, binding: Option<PathBuf>) -> Login {
    Login {
        url: url.to_owned(),
        token: token.to_owned(),
        token_file: None,
        binding_file: binding,
        name: name.to_owned(),
        kind: "desktop".to_owned(),
    }
}
