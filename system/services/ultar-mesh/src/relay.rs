//! Devices that are not in the same network reach each other through the relay of the
//! Ultar account server. The relay forwards frames between devices of the same account
//! and sees ciphertext only: the Noise channel runs end to end inside it, and a device
//! met through the relay is paired with a code like any other – the server is not trusted
//! to say who belongs to the person.
//!
//! Frame (binary): `[type:1][key:32][session:8][payload]`, type 1 = open, 2 = data,
//! 3 = close, 4 = unreachable. The sender writes the target into `key`; the relay replaces
//! it with the sender. The login is one JSON text; its field names are those of the server.
//!
//! The relay enters a mesh key only with the device key's binding for it
//! (`docs/archiv/DEVICE-IDENTITY.md` §4.1), so the login carries the binding the account service
//! wrote. Without one this device does not sign in at all, and [`Relay::state`] says why.

use crate::binding::{now, Binding};
use crate::relay_line::{self, waiting, Need, Pulse, Socket};
use crate::secure::{Rx, Tx};
use rand::Rng;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tungstenite::Message;

const OPEN: u8 = 1;
const DATA: u8 = 2;
const CLOSE: u8 = 3;
const UNREACHABLE: u8 = 4;
const HEAD: usize = 41;
const MAX_WAIT: u64 = 30;
/// Seconds a refused binding is held back when neither token nor binding change. The relay
/// refuses the same statement again, so asking sooner only loads it.
const REFUSED_WAIT: u64 = 600;

/// How this device signs in at the relay.
#[derive(Clone, Debug)]
pub struct Login {
    /// Address of the relay (`wss://…`).
    pub url: String,
    /// The account's device token.
    pub token: String,
    /// A file with the token, read again before every connection: the account service writes
    /// it after sign-in and removes it on sign-out, so the relay follows without a restart.
    /// When set, it is used instead of `token`; while it is missing the relay waits.
    pub token_file: Option<std::path::PathBuf>,
    /// The file with the device key's binding of this device's mesh key, read again before
    /// every connection like the token. While it is missing or not valid for the mesh key
    /// (`None` as well) this device does not sign in.
    pub binding_file: Option<std::path::PathBuf>,
    /// This device's name (data), as it is at each connection.
    pub name: crate::own_name::OwnName,
    /// Its kind as a word.
    pub kind: String,
}

/// Where the connection to the relay stands and, when it is not up, why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Not signed in: not tried yet, or the relay cannot be reached (tried again with
    /// growing pauses).
    Offline,
    /// Signed in.
    Online,
    /// No device token: nobody is signed in to the account on this device.
    NoToken,
    /// No valid binding of the mesh key: this device has no device key (not signed in, or
    /// it was removed from the account). Nothing is sent to the relay.
    NoBinding,
    /// The relay refused the token.
    TokenRefused,
    /// The relay refused the binding: the device key is not an active device of the account,
    /// or relay and device do not agree on the binding (one of them needs an update). Not
    /// tried again until token or binding change (or [`REFUSED_WAIT`] passed).
    BindingRefused,
}

impl State {
    /// The state as the bus names it (`mesh.relay`).
    pub fn on_bus(self) -> ultar_bus::messages::mesh::RelayState {
        use ultar_bus::messages::mesh::RelayState;
        match self {
            State::Offline => RelayState::Offline,
            State::Online => RelayState::Online,
            State::NoToken => RelayState::NoToken,
            State::NoBinding => RelayState::NoBinding,
            State::TokenRefused => RelayState::TokenRefused,
            State::BindingRefused => RelayState::BindingRefused,
        }
    }

    /// The log message for this state.
    pub fn log_key(self) -> &'static str {
        match self {
            State::Offline => "mesh.relay_offline",
            State::Online => "mesh.relay_online",
            State::NoToken => "mesh.relay_no_token",
            State::NoBinding => "mesh.relay_no_binding",
            State::TokenRefused => "mesh.relay_token_refused",
            State::BindingRefused => "mesh.relay_binding_refused",
        }
    }
}

/// What this device signs in with.
#[derive(PartialEq, Eq)]
struct Entry {
    token: String,
    binding: String,
    /// When the binding ends (Unix seconds): the connection ends then at the latest.
    ends: u64,
}

/// How often a connection looks whether token and binding still hold.
const RECHECK: Duration = Duration::from_secs(5);

fn entry(login: &Login, own: &[u8]) -> Result<Entry, State> {
    let token = match &login.token_file {
        Some(file) => std::fs::read_to_string(file)
            .ok()
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty() && t.len() <= 4096)
            .ok_or(State::NoToken)?,
        None => login.token.clone(),
    };
    let file = login.binding_file.as_deref().ok_or(State::NoBinding)?;
    let binding = Binding::read(file, own, now()).ok_or(State::NoBinding)?;
    Ok(Entry {
        token,
        binding: binding.line(),
        ends: binding.ends(),
    })
}

/// What the relay's first answer means.
fn answer(text: &str) -> Result<(), State> {
    let value = serde_json::from_str::<serde_json::Value>(text).unwrap_or_default();
    match (value["typ"].as_str(), value["code"].as_str()) {
        (Some("bereit"), _) => Ok(()),
        (Some("fehler"), Some("binding_required" | "binding_invalid" | "binding_expired")) => {
            Err(State::BindingRefused)
        }
        (Some("fehler"), _) if value["text"] == "anmeldung" => Err(State::TokenRefused),
        _ => Err(State::Offline),
    }
}

type Session = (Vec<u8>, [u8; 8]);
type Inbox = mpsc::Sender<Option<Vec<u8>>>;
/// A connection through the relay: its two halves.
pub type Halves = (Box<dyn Tx>, Box<dyn Rx>);

/// The connection to the relay.
pub struct Relay {
    out: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    sessions: Mutex<HashMap<Session, Inbox>>,
    devices: Mutex<Vec<Vec<u8>>>,
    state: Mutex<State>,
    stop: AtomicBool,
}

fn frame(kind: u8, key: &[u8], session: &[u8; 8], payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEAD + payload.len());
    bytes.push(kind);
    bytes.extend_from_slice(key);
    bytes.extend_from_slice(session);
    bytes.extend_from_slice(payload);
    bytes
}

struct Out {
    relay: Arc<Relay>,
    session: Session,
}

impl Tx for Out {
    fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let (key, session) = &self.session;
        self.relay.write(frame(DATA, key, session, bytes))
    }

    fn close(&mut self) {
        let (key, session) = &self.session;
        let _ = self.relay.write(frame(CLOSE, key, session, &[]));
        self.relay.end(|s| *s == self.session);
    }
}

struct In {
    inbox: mpsc::Receiver<Option<Vec<u8>>>,
    limit: Option<Duration>,
}

impl Rx for In {
    fn recv(&mut self) -> std::io::Result<Vec<u8>> {
        let got = match self.limit {
            Some(time) => self.inbox.recv_timeout(time).ok(),
            None => self.inbox.recv().ok(),
        };
        got.flatten()
            .ok_or_else(|| std::io::ErrorKind::ConnectionReset.into())
    }

    fn limit(&mut self, time: Option<Duration>) {
        self.limit = time;
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() != 64 {
        return None;
    }
    (0..32)
        .map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}

impl Relay {
    fn write(&self, bytes: Vec<u8>) -> std::io::Result<()> {
        let gone = || std::io::Error::from(std::io::ErrorKind::NotConnected);
        let out = self.out.lock().map_err(|_| gone())?;
        out.as_ref()
            .ok_or_else(gone)?
            .send(bytes)
            .map_err(|_| gone())
    }

    fn halves(self: &Arc<Self>, session: Session) -> Option<Halves> {
        let (inbox, rx) = mpsc::channel();
        self.sessions.lock().ok()?.insert(session.clone(), inbox);
        let out = Out {
            relay: self.clone(),
            session,
        };
        let rx = In {
            inbox: rx,
            limit: None,
        };
        Some((Box::new(out), Box::new(rx)))
    }

    /// Opens a connection to the device with the static key `key` through the relay.
    pub fn open(self: &Arc<Self>, key: &[u8]) -> Option<Halves> {
        let mut session = [0u8; 8];
        rand::thread_rng().fill(&mut session);
        let halves = self.halves((key.to_owned(), session))?;
        self.write(frame(OPEN, key, &session, &[])).ok()?;
        Some(halves)
    }

    /// Ends the sessions `which` names, as when the other side closed them.
    fn end(&self, which: impl Fn(&Session) -> bool) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.retain(|session, inbox| {
                let ends = which(session);
                if ends {
                    let _ = inbox.send(None);
                }
                !ends
            });
        }
    }

    /// The static keys of the account's other devices that are at the relay now.
    pub fn devices(&self) -> Vec<Vec<u8>> {
        self.devices.lock().map(|d| d.clone()).unwrap_or_default()
    }

    /// Leaves the relay for good.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn text(&self, text: &str, own: &[u8]) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return;
        };
        if value["typ"] != "geraete" {
            return;
        }
        let list = value["liste"].as_array().cloned().unwrap_or_default();
        let keys: Vec<Vec<u8>> = list
            .iter()
            .filter_map(|d| unhex(d["pk"].as_str()?))
            .filter(|key| key != own)
            .collect();
        // A device that left cannot say goodbye any more: what ran with it is over. Without this a
        // device that came back was taken for connected here, while it had no channel itself.
        let mut left = Vec::new();
        if let Ok(mut devices) = self.devices.lock() {
            left = std::mem::replace(&mut *devices, keys);
            left.retain(|key| !devices.contains(key));
        }
        self.end(|(key, _)| left.contains(key));
    }

    fn binary(self: &Arc<Self>, bytes: &[u8], incoming: &mpsc::Sender<Halves>) {
        if bytes.len() < HEAD {
            return;
        }
        let mut session = [0u8; 8];
        session.copy_from_slice(&bytes[33..HEAD]);
        let key = (bytes[1..33].to_vec(), session);
        match bytes[0] {
            OPEN => {
                if let Some(halves) = self.halves(key) {
                    let _ = incoming.send(halves);
                }
            }
            DATA => {
                let given = self.sessions.lock().is_ok_and(|sessions| {
                    let inbox = sessions.get(&key);
                    inbox.is_some_and(|i| i.send(Some(bytes[HEAD..].to_vec())).is_ok())
                });
                if !given {
                    // from before this device started again: the other side takes it for open
                    let (key, session) = &key;
                    let _ = self.write(frame(CLOSE, key, session, &[]));
                }
            }
            CLOSE | UNREACHABLE => self.end(|s| *s == key),
            _ => {}
        }
    }

    fn sign_in(login: &Login, own: &[u8], entry: &Entry) -> Result<Socket, State> {
        let mut socket = relay_line::connect(&login.url).ok_or(State::Offline)?;
        let hello = serde_json::json!({
            "token": entry.token, "pk": hex(own), "name": login.name.get(),
            "ausgabe": login.kind, "rolle": "dienst", "kerne": 0, "frei": 0,
            "beglaubigung": entry.binding,
        });
        socket
            .send(Message::Text(hello.to_string()))
            .map_err(|_| State::Offline)?;
        match socket.read() {
            Ok(Message::Text(text)) => answer(&text).map(|()| socket),
            _ => Err(State::Offline),
        }
    }

    /// One connection, from sign-in to its end. `Err`: it never came up, and why.
    fn session(
        self: &Arc<Self>,
        login: &Login,
        own: &[u8],
        entry: &Entry,
        incoming: &mpsc::Sender<Halves>,
    ) -> Result<(), State> {
        let mut socket = Self::sign_in(login, own, entry)?;
        relay_line::poll(&mut socket);
        let (out, queued) = mpsc::channel::<Vec<u8>>();
        *self.out.lock().map_err(|_| State::Offline)? = Some(out);
        self.set(State::Online);
        let _ = self.serve(&mut socket, (login, own, entry), &queued, incoming);
        Ok(())
    }

    /// Carries frames until the connection ends (`None`) or the relay is left (`Some`). It
    /// also ends when this device changed the network or the relay answers no more, when the
    /// binding it signed in with ended, or token or binding changed
    /// (withdrawn, renewed): the next sign-in shows what holds now, or none is made.
    fn serve(
        self: &Arc<Self>,
        socket: &mut Socket,
        (login, own, signed_in): (&Login, &[u8], &Entry),
        queued: &mpsc::Receiver<Vec<u8>>,
        incoming: &mpsc::Sender<Halves>,
    ) -> Option<()> {
        let mut checked = std::time::Instant::now();
        let mut pulse = Pulse::new(now());
        while !self.stop.load(Ordering::SeqCst) {
            if checked.elapsed() >= RECHECK {
                checked = std::time::Instant::now();
                let ended = now() >= signed_in.ends || relay_line::moved(socket);
                if ended || entry(login, own).ok().as_ref() != Some(signed_in) {
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return None;
                }
            }
            match pulse.need(now()) {
                Need::Word => socket.write(Message::Ping(Vec::new())).ok()?,
                Need::End => return None,
                Need::Nothing => {}
            }
            for bytes in queued.try_iter().take(256) {
                socket.write(Message::Binary(bytes)).ok()?;
            }
            match socket.flush() {
                Err(e) if !waiting(&e) => return None,
                _ => {}
            }
            let got = socket.read();
            if got.is_ok() {
                pulse.heard(now());
            }
            match got {
                Ok(Message::Binary(bytes)) => self.binary(&bytes, incoming),
                Ok(Message::Text(text)) => self.text(&text, own),
                Ok(Message::Close(_)) => return None,
                Err(e) if !waiting(&e) => return None,
                _ => {}
            }
        }
        let _ = socket.close(None);
        Some(())
    }

    /// Where the connection stands and, when it is not up, why.
    pub fn state(&self) -> State {
        self.state.lock().map_or(State::Offline, |s| *s)
    }

    fn set(&self, state: State) {
        if let Ok(mut now) = self.state.lock() {
            *now = state;
        }
    }

    /// Waits `wait` seconds before the next try. After a refused binding (`held`: what was
    /// refused) it waits until token or binding differ from that, at most [`REFUSED_WAIT`].
    fn pause(&self, wait: u64, login: &Login, own: &[u8], held: Option<&Entry>) {
        let seconds = if held.is_some() { REFUSED_WAIT } else { wait };
        for _ in 0..seconds {
            for _ in 0..10 {
                if self.stop.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if held.is_some_and(|held| entry(login, own).ok().as_ref() != Some(held)) {
                return;
            }
        }
    }

    /// Signs in and stays there until the relay is left.
    fn run(self: &Arc<Self>, login: &Login, own: &[u8], incoming: &mpsc::Sender<Halves>) {
        let mut wait = 1;
        while !self.stop.load(Ordering::SeqCst) {
            let entry = entry(login, own);
            let ended = match &entry {
                Ok(entry) => self.session(login, own, entry, incoming),
                Err(state) => Err(*state),
            };
            self.forget();
            let state = ended.err().unwrap_or(State::Offline);
            self.set(state);
            wait = if ended.is_ok() {
                1
            } else {
                (wait * 2).min(MAX_WAIT)
            };
            let held = entry.as_ref().ok();
            self.pause(
                wait,
                login,
                own,
                held.filter(|_| state == State::BindingRefused),
            );
        }
    }

    fn forget(&self) {
        if let Ok(mut out) = self.out.lock() {
            *out = None;
        }
        self.end(|_| true);
        if let Ok(mut devices) = self.devices.lock() {
            devices.clear();
        }
    }

    /// Signs in at the relay and stays there (reconnecting with growing pauses).
    /// Connections other devices open arrive on `incoming`.
    pub fn start(login: Login, own: Vec<u8>, incoming: mpsc::Sender<Halves>) -> Arc<Self> {
        let relay = Arc::new(Self {
            out: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            devices: Mutex::new(Vec::new()),
            state: Mutex::new(State::Offline),
            stop: AtomicBool::new(false),
        });
        let worker = relay.clone();
        let _ = std::thread::Builder::new().spawn(move || worker.run(&login, &own, &incoming));
        relay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_travel_as_lower_case_hex() {
        let key: Vec<u8> = (0..32).collect();
        assert_eq!(unhex(&hex(&key)), Some(key));
        assert_eq!(unhex("zz"), None);
        assert_eq!(unhex(&"g".repeat(64)), None);
        let f = frame(DATA, &[7; 32], &[1; 8], b"xy");
        assert_eq!((f.len(), f[0], f[HEAD]), (HEAD + 2, DATA, b'x'));
    }

    #[test]
    fn the_relays_first_answer_says_how_to_go_on() {
        assert_eq!(answer(r#"{"typ":"bereit"}"#), Ok(()));
        for code in ["binding_required", "binding_invalid", "binding_expired"] {
            let text = format!(r#"{{"typ":"fehler","text":"beglaubigung","code":"{code}"}}"#);
            assert_eq!(answer(&text), Err(State::BindingRefused));
        }
        let token = r#"{"typ":"fehler","text":"anmeldung"}"#;
        assert_eq!(answer(token), Err(State::TokenRefused));
        for other in [
            r#"{"typ":"fehler","text":"zu viele Verbindungen"}"#,
            "",
            "bereit",
            "[]",
        ] {
            assert_eq!(answer(other), Err(State::Offline), "{other}");
        }
    }
}
