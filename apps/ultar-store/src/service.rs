//! The Store's background service (`ultar-store --service`, `[service]` of the manifest):
//! it looks for app updates while the Store window is closed, so the person learns about
//! them from a notification – and, when they allowed it (`updates.auto_apps`), finds their
//! apps updated in the morning.
//!
//! The launcher starts it once after a sign-in (permission `background`). It wakes every
//! [`WAKE`] and on a changed setting or connection, loads the signed catalogue at most every
//! [`FETCH_EVERY`] (the same verified, cached source the window uses) and decides with
//! [`crate::watch`]. The buttons of its notification install the waiting updates without the
//! window ("Update", [`Watcher::update_now`]), put the notification away ("Later") or open the
//! Updates page (`store://updates`). It installs through `launcher.install` like the window: the launcher
//! verifies every package and keeps the app's data.
//!
//! Meanwhile it answers the helper's `store.search` from the loaded catalogue ([`crate::ask`]).
//!
//! When the Store itself was updated the service ends; the launcher starts the new version
//! (`restart = "always"`).

use crate::backend::SystemBackend;
use crate::follow::{follow_net, follow_settings, SharedMetered, SharedSettings};
use crate::settings::AppUpdateSettings;
use crate::state::InstalledApp;
use crate::watch::{self, Apps, Desk, Note, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ultar_bus::messages::launcher::{self, Role};
use ultar_bus::messages::notify::{
    Action, Body, Category, InvokedHint, Post, TakeInvoked, Urgency,
};
use ultar_bus::{Client, ClientOptions, Text, TextArg};

/// Pause after the start before the first look (the session settles, the network comes up).
pub const FIRST_LOOK: Duration = Duration::from_secs(90);
/// How often the service looks without news (the install window opens with time).
pub const WAKE: Duration = Duration::from_secs(30 * 60);
/// How often the catalogue is loaded from its source.
pub const FETCH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// File in the Store's data area that remembers the set of updates announced last.
pub const NOTIFIED_FILE: &str = "updates-notified";
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// The Store's bus name.
const BUS_NAME: &str = "app.store";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The notification for `note` (texts: the shell's catalogue, `desk.note.apps.*`).
pub fn post_for(note: Note) -> Post {
    let (title, count, urgency) = match note {
        Note::Available(n) => (watch::AVAILABLE_KEY, n, Urgency::Normal),
        Note::Updated(n) => (watch::UPDATED_KEY, n, Urgency::Low),
    };
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    let button = |id: &str, key: &str| Action {
        id: id.to_owned(),
        label: Text::key(key),
    };
    let actions = match note {
        // board CompactUpdateNotice: "Update" installs without the Store, "Later" puts the
        // notification away; the Updates page stays reachable
        Note::Available(_) => vec![
            button(watch::UPDATE_ACTION, watch::UPDATE_KEY),
            button(watch::LATER_ACTION, watch::LATER_KEY),
            button(watch::SHOW_ACTION, watch::SHOW_KEY),
        ],
        Note::Updated(_) => vec![button(watch::SHOW_ACTION, watch::SHOW_KEY)],
    };
    Post {
        urgency,
        category: Category::System,
        app_id: watch::APP_ID.to_owned(),
        title: Text::key(title).with(TextArg::Number(count)),
        body: Body::Localized(Text::key(watch::KEEP_DATA_KEY)),
        actions,
    }
}

/// What `launcher.list` says, as the watcher needs it. The Store counts as running only
/// while its window is open (this service is the Store too).
pub fn apps_from(list: launcher::ListReply) -> Apps {
    let mut apps = Apps::default();
    for app in list.apps {
        let active = |role: Option<Role>| {
            app.instances
                .iter()
                .any(|i| i.state.is_active() && role.is_none_or(|r| i.role == r))
        };
        if app.app == watch::OWN_APP {
            apps.store_open = active(Some(Role::Ui));
            if apps.store_open {
                apps.running.insert(app.app.clone());
            }
        } else if active(None) {
            apps.running.insert(app.app.clone());
        }
        apps.installed.push(InstalledApp {
            id: app.app,
            version: app.version,
            size: app.size_bytes,
            last_used_ms: None,
        });
    }
    apps
}

/// [`Desk`] over the bus.
struct BusDesk(Client);

impl Desk for BusDesk {
    fn apps(&self) -> Option<Apps> {
        self.0
            .call(&launcher::List {}, CALL_TIMEOUT)
            .ok()
            .map(apps_from)
    }

    fn tell(&self, note: Note) -> bool {
        self.0.call(&post_for(note), CALL_TIMEOUT).is_ok()
    }

    fn held(&self, app: &str) -> Option<String> {
        let ask = launcher::History {
            app: app.to_owned(),
        };
        let reply = self.0.call(&ask, CALL_TIMEOUT).ok()?;
        let history = crate::backend::versions::history_of(app, reply);
        history.held().map(str::to_owned)
    }
}

/// Opens the Store's Updates page: with the URI for a fresh window, else the window that is
/// open already comes to the front. The person pressed the button for it: the shell gives the
/// window its sign.
fn show_updates(client: &Client) {
    let start = launcher::Start {
        app: watch::OWN_APP.to_owned(),
        role: Role::Ui,
        activation_token: None,
        uri: Some(watch::UPDATES_URI.to_owned()),
        new_window: false,
    };
    let start = start.signed(client);
    if client.call(&start, CALL_TIMEOUT).is_err() {
        let _ = client.call(&launcher::Start { uri: None, ..start }, CALL_TIMEOUT);
    }
}

/// Follows the pressed buttons of the Store's notifications (`notify.invoked` is only a
/// hint; the service fetches its own). "Update" is done by the service's loop: it sets
/// `update` and wakes it.
fn follow_buttons(client: Client, update: Arc<AtomicBool>, wake: mpsc::Sender<()>) {
    let _ = std::thread::Builder::new()
        .name("store-notes".into())
        .spawn(move || {
            let Ok(hints) = client.subscribe::<InvokedHint>() else {
                return;
            };
            while let Ok(hint) = hints.recv() {
                if hint.sender != BUS_NAME {
                    continue;
                }
                let Ok(taken) = client.call(&TakeInvoked {}, CALL_TIMEOUT) else {
                    continue;
                };
                if taken.invoked.iter().any(|i| i.action == watch::SHOW_ACTION) {
                    show_updates(&client);
                }
                if taken
                    .invoked
                    .iter()
                    .any(|i| i.action == watch::UPDATE_ACTION)
                {
                    update.store(true, Ordering::SeqCst);
                    let _ = wake.send(());
                }
            }
        });
}

fn read_notified(dir: Option<&Path>) -> String {
    dir.and_then(|d| std::fs::read_to_string(d.join(NOTIFIED_FILE)).ok())
        .filter(|text| text.len() <= 64 * 1024)
        .unwrap_or_default()
}

fn save_notified(dir: Option<&Path>, stamp: &str) {
    let Some(dir) = dir else {
        return;
    };
    let file = dir.join(NOTIFIED_FILE);
    if stamp.is_empty() {
        let _ = std::fs::remove_file(file);
    } else {
        let _ = std::fs::write(file, stamp);
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Runs the service until the bus ends or the Store itself was updated.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let Some(socket) = std::env::var_os("ULTAR_BUS_SOCKET").map(PathBuf::from) else {
        // without the bus there is nobody to ask and nobody to tell
        std::thread::sleep(FIRST_LOOK);
        return Ok(());
    };
    let client = Client::connect(socket.as_path(), ClientOptions::named(BUS_NAME))?;
    let backend = SystemBackend::new(crate::source::from_env(), Some(socket))?;
    let settings: SharedSettings = Arc::new(Mutex::new(AppUpdateSettings::default()));
    let metered: SharedMetered = Arc::new(Mutex::new(None));
    let (tick_tx, tick) = mpsc::channel();
    follow_settings(client.clone(), Arc::clone(&settings), tick_tx.clone());
    let update = Arc::new(AtomicBool::new(false));
    follow_buttons(client.clone(), Arc::clone(&update), tick_tx.clone());
    follow_net(client.clone(), Arc::clone(&metered), tick_tx);
    let data = crate::data_dir();
    let desk = BusDesk(client.clone());
    let catalog = crate::ask::Shared::default();
    crate::ask::serve(
        client.clone(),
        Arc::clone(&catalog),
        ultar_i18n::Lang::from_env(),
    );
    let mut watcher = Watcher::new(read_notified(data.as_deref()));
    let mut fetched: Option<Instant> = None;
    // like the window's start: loaded package files left behind for more than a day go
    // (bounded; OFFEN-PLAN 2.14)
    backend.sweep_package_cache();
    std::thread::sleep(FIRST_LOOK);
    while client.is_connected() {
        while tick.try_recv().is_ok() {}
        let current = lock(&settings).clone();
        let allowed = current.allowed_now(now_secs(), *lock(&metered));
        let fetch = fetched.is_none_or(|at| at.elapsed() >= FETCH_EVERY);
        let before = watcher.notified().to_owned();
        let looked = if update.swap(false, Ordering::SeqCst) {
            watcher.update_now(&backend, &desk)
        } else {
            watcher.look(&backend, &desk, &current, allowed, fetch)
        };
        if fetch && watcher.has_catalog() {
            fetched = Some(Instant::now());
            *lock(&catalog) = watcher.catalog().cloned();
        }
        if watcher.notified() != before {
            save_notified(data.as_deref(), watcher.notified());
        }
        if looked.restart {
            return Ok(());
        }
        match tick.recv_timeout(WAKE) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            // the followers ended: the bus is gone
            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(WAKE),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::launcher::{AppStatus, InstanceState, InstanceStatus, ListReply};

    fn status(app: &str, instances: &[(Role, InstanceState)]) -> AppStatus {
        AppStatus {
            app: app.into(),
            uid: 20000,
            profile: "app.system".into(),
            version: "1.0.0".into(),
            instances: instances
                .iter()
                .map(|(role, state)| InstanceStatus {
                    role: *role,
                    state: *state,
                    pid: 1,
                    restarts: 0,
                    last_exit: None,
                })
                .collect(),
            size_bytes: None,
        }
    }

    #[test]
    fn the_stores_own_service_does_not_count_as_running() {
        let run = InstanceState::Running;
        let apps = apps_from(ListReply {
            apps: vec![
                status("store", &[(Role::Service, run)]),
                status("doc", &[(Role::Ui, run)]),
                status("pdf", &[(Role::Ui, InstanceState::Stopped)]),
                status("mesh", &[(Role::Service, run)]),
            ],
        });
        assert!(!apps.store_open);
        let running: Vec<&str> = apps.running.iter().map(String::as_str).collect();
        assert_eq!(running, ["doc", "mesh"]);
        assert_eq!(apps.installed.len(), 4);
        let open = apps_from(ListReply {
            apps: vec![status("store", &[(Role::Service, run), (Role::Ui, run)])],
        });
        assert!(open.store_open && open.running.contains("store"));
    }

    #[test]
    fn the_measured_size_of_the_launcher_is_passed_on() {
        let mut sized = status("doc", &[]);
        sized.size_bytes = Some(4096);
        let apps = apps_from(ListReply {
            apps: vec![sized, status("pdf", &[])],
        });
        let sizes: Vec<Option<u64>> = apps.installed.iter().map(|a| a.size).collect();
        assert_eq!(sizes, [Some(4096), None]);
    }

    #[test]
    fn the_notes_say_how_many_and_that_the_data_stays() {
        let post = post_for(Note::Available(3));
        assert_eq!(post.title.key, watch::AVAILABLE_KEY);
        assert_eq!(post.title.args, [TextArg::Number(3)]);
        assert_eq!(post.body, Body::Localized(Text::key(watch::KEEP_DATA_KEY)));
        let ids: Vec<&str> = post.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                watch::UPDATE_ACTION,
                watch::LATER_ACTION,
                watch::SHOW_ACTION
            ]
        );
        assert_eq!(post.urgency, Urgency::Normal);
        let done = post_for(Note::Updated(1));
        assert_eq!(
            done.actions.len(),
            1,
            "nothing waits: no \"update\", no \"later\""
        );
        assert_eq!(done.title.key, watch::UPDATED_KEY);
        assert_eq!(done.urgency, Urgency::Low);
    }

    #[test]
    fn the_announced_set_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_notified(Some(dir.path())), "");
        save_notified(Some(dir.path()), "doc@0.9.0\n");
        assert_eq!(read_notified(Some(dir.path())), "doc@0.9.0\n");
        save_notified(Some(dir.path()), "");
        assert!(!dir.path().join(NOTIFIED_FILE).exists());
    }
}
