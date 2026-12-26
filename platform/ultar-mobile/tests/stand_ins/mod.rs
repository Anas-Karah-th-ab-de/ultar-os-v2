//! The services the phone's two programs talk to in `e2e.rs`, on the test's bus.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::auth::{
    Outcome, UserInfo, Users, UsersReply, Verify, VerifyReply, ERROR_UNREADABLE, SERVICE as AUTH,
};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply, Start, SERVICE as LAUNCHER};
use ultar_bus::messages::session::{SessionOutcome, SessionReply, SessionState, SignedIn};
use ultar_bus::{Client, ClientOptions, ErrorCode};

/// A launcher on the bus (lists five apps, records starts and whether they came with the sign
/// of the person's tap), and the hardware services.
pub fn services(bus: &Path, stop: &Arc<AtomicBool>, starts: &Arc<Mutex<Vec<String>>>) {
    let (bus2, stop2, starts2) = (bus.to_owned(), stop.clone(), starts.clone());
    std::thread::spawn(move || {
        let client = Client::connect(&bus2, ClientOptions::named("launcher")).unwrap();
        let endpoint = client.register(LAUNCHER).unwrap();
        while !stop2.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if request.decode::<List>().is_ok() {
                let apps = ["settings", "files", "phone", "store", "browser"]
                    .iter()
                    .map(|a| AppStatus {
                        app: (*a).into(),
                        uid: 0,
                        profile: String::new(),
                        version: String::new(),
                        instances: Vec::new(),
                        size_bytes: None,
                    })
                    .collect();
                let _ = request.reply(&ListReply { apps });
            } else if let Ok(s) = request.decode::<Start>() {
                let sign = s.activation_token.map(|_| " with the sign");
                let line = format!("{}{}", s.app, sign.unwrap_or_default());
                starts2.lock().unwrap().push(line);
                let reply = ultar_bus::messages::launcher::StartReply {
                    state: ultar_bus::messages::launcher::InstanceState::Running,
                    pid: 1,
                    already: false,
                    opened: false,
                };
                let _ = request.reply(&reply);
            }
        }
    });
    hardware(bus, stop, starts);
}

/// The power service's torch and the radio service's mobile data: every switch is recorded
/// in `asked` as `torch=on` / `data=on`.
fn hardware(bus: &Path, stop: &Arc<AtomicBool>, asked: &Arc<Mutex<Vec<String>>>) {
    use ultar_bus::messages::modem::{ModemData, ModemSetData};
    use ultar_bus::messages::power::{Torch, TorchReply};
    for service in ["power", "modem"] {
        let (bus2, stop2, asked2) = (bus.to_owned(), stop.clone(), asked.clone());
        std::thread::spawn(move || {
            let client = Client::connect(&bus2, ClientOptions::named(service)).unwrap();
            let endpoint = client.register(service).unwrap();
            while !stop2.load(Ordering::SeqCst) {
                let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                    continue;
                };
                if let Ok(t) = request.decode::<Torch>() {
                    if let Some(on) = t.on {
                        asked2.lock().unwrap().push(format!("torch={on}"));
                    }
                    let _ = request.reply(&TorchReply {
                        present: true,
                        on: t.on.unwrap_or(false),
                    });
                } else if let Ok(d) = request.decode::<ModemSetData>() {
                    if let Some(on) = d.on {
                        asked2.lock().unwrap().push(format!("data={on}"));
                    }
                    let _ = request.reply(&ModemData {
                        on: d.on.unwrap_or(false),
                    });
                }
            }
        });
    }
}

/// The authentication service: the accounts `names`, each with the password "geheim1".
pub fn auth(bus: &Path, stop: &Arc<AtomicBool>, names: &'static [&'static str]) {
    let (bus3, stop3) = (bus.to_owned(), stop.clone());
    std::thread::spawn(move || {
        let client = Client::connect(&bus3, ClientOptions::named("authd")).unwrap();
        let endpoint = client.register(AUTH).unwrap();
        while !stop3.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if request.decode::<Users>().is_ok() {
                let user = |name: &&str| UserInfo {
                    name: (*name).into(),
                    display_name: (*name).into(),
                    has_pin: false,
                    admin: *name == "anas",
                };
                let users = names.iter().map(user).collect();
                let _ = request.reply(&UsersReply { users });
            } else if let Ok(v) = request.decode::<Verify>() {
                let known = names.contains(&v.user.as_str());
                let outcome = if known && v.secret.expose() == "geheim1" {
                    Outcome::Granted
                } else {
                    Outcome::Denied {
                        retry_after_ms: 300,
                    }
                };
                let _ = request.reply(&VerifyReply { outcome });
            }
        }
    });
}

/// An authentication service that cannot read its accounts.
pub fn auth_unreadable(bus: &Path, stop: &Arc<AtomicBool>) {
    let (bus, stop) = (bus.to_owned(), stop.clone());
    std::thread::spawn(move || {
        let client = Client::connect(&bus, ClientOptions::named("authd")).unwrap();
        let endpoint = client.register(AUTH).unwrap();
        while !stop.load(Ordering::SeqCst) {
            if let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) {
                let _ = request.fail(ErrorCode::Service(ERROR_UNREADABLE));
            }
        }
    });
}

/// The session service: whom it was asked to let in, and what it answers next.
#[derive(Default)]
pub struct Session {
    pub asked: Mutex<Vec<String>>,
    pub answers: Mutex<Vec<SessionOutcome>>,
}

/// Serves `session.signed_in` from `session.answers` (first to last), nobody signed in at first.
pub fn session(bus: &Path, stop: &Arc<AtomicBool>) -> (Client, Arc<Session>) {
    let client = Client::connect(bus, ClientOptions::named("sessiond")).unwrap();
    client.publish(&SessionState::default()).unwrap();
    let session = Arc::new(Session::default());
    let (serving, stop, shared) = (client.clone(), stop.clone(), session.clone());
    std::thread::spawn(move || {
        let endpoint = serving.register("session").unwrap();
        while !stop.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            let user = request.decode::<SignedIn>().unwrap().user;
            let outcome = shared.answers.lock().unwrap().remove(0);
            if outcome == SessionOutcome::Done {
                let state = SessionState {
                    user: Some(user.clone()),
                    signed_in: vec![user.clone()],
                };
                serving.publish(&state).unwrap();
            }
            shared.asked.lock().unwrap().push(user);
            let _ = request.reply(&SessionReply { outcome });
        }
    });
    (client, session)
}

/// The user id of this process, as the compositor sees it.
pub fn my_uid() -> u32 {
    let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}
