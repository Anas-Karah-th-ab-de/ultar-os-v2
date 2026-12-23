//! The services the phone's two programs talk to in `e2e.rs`, on the test's bus.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::auth::{
    Outcome, UserInfo, Users, UsersReply, Verify, VerifyReply, SERVICE as AUTH,
};
use ultar_bus::messages::launcher::{AppStatus, List, ListReply, Start, SERVICE as LAUNCHER};
use ultar_bus::{Client, ClientOptions};

/// A launcher on the bus (lists five apps, records starts), and the hardware services.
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
                starts2.lock().unwrap().push(s.app);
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

/// The authentication service: account "anas", password "geheim1" (none with `accounts` off).
pub fn auth(bus: &Path, stop: &Arc<AtomicBool>, accounts: bool) {
    let (bus3, stop3) = (bus.to_owned(), stop.clone());
    std::thread::spawn(move || {
        let client = Client::connect(&bus3, ClientOptions::named("authd")).unwrap();
        let endpoint = client.register(AUTH).unwrap();
        while !stop3.load(Ordering::SeqCst) {
            let Ok(request) = endpoint.recv_timeout(Duration::from_millis(50)) else {
                continue;
            };
            if request.decode::<Users>().is_ok() {
                let anas = UserInfo {
                    name: "anas".into(),
                    display_name: "Anas".into(),
                    has_pin: false,
                    admin: true,
                };
                let users = if accounts { vec![anas] } else { Vec::new() };
                let _ = request.reply(&UsersReply { users });
            } else if let Ok(v) = request.decode::<Verify>() {
                let outcome = if v.user == "anas" && v.secret.expose() == "geheim1" {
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
