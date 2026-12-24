//! The launcher follows the settings and the session on a bus connection of its own: it
//! reads `apps.default.*`, `apps.autostart` and the downloads clean-up
//! (`storage.clean_downloads`, `_days`) at start, takes `settings.changed` at runtime
//! ([`crate::defaults`], [`crate::clean`]), starts the autostart apps and the apps' background
//! services once after a sign-in (`session.state`) and cleans the person in front's downloads folder once a day (their
//! id from `account.users`). The launcher owns the file areas, so this work is its own –
//! the volume service handles untrusted USB file systems and must not reach the areas.
//! It tells the settings service whom the apps in the background run for ([`crate::owners`]).
//! Where cells are put to sleep it also takes the two reports the light sleep needs
//! (`shell.windows`, `audio.streams`: [`crate::sleep`]).
//! Without the bus the launcher still starts apps on request; only the defaults stay at
//! the schema's, no autostart happens and nothing is cleaned.

use crate::clean::{CLEAN_DAYS, CLEAN_DOWNLOADS};
use crate::defaults::AUTOSTART;
use crate::launcher::Launcher;
use crate::sleep::Reports;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::launcher::{Kind, Owners, Role};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get};
use ultar_bus::messages::shell::ShellWindows;
use ultar_bus::{BusError, Client, TypedSubscription};
use ultar_service::log::{Level, Record};
use ultar_service::{BusSession, Lifecycle, SessionOptions, State};

/// Pause before the bus is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// How often the topics are looked at while nothing arrives.
const POLL: Duration = Duration::from_millis(200);

/// Reads the followed settings once into the launcher (the schema's defaults stay for any
/// key the settings service does not answer).
fn read_start(client: &Client, launcher: &Launcher) {
    for kind in Kind::ALL {
        let key = kind.key();
        if let Ok(reply) = client.call(&Get { key: key.clone() }, RETRY) {
            if let Some(value) = reply.value {
                launcher.follow_setting(&key, &value);
            }
        }
    }
    let keys = [AUTOSTART, CLEAN_DOWNLOADS, CLEAN_DAYS]
        .into_iter()
        .chain(crate::look::KEYS);
    for key in keys {
        let key = key.to_owned();
        if let Ok(reply) = client.call(&Get { key: key.clone() }, RETRY) {
            if let Some(value) = reply.value {
                launcher.follow_setting(&key, &value);
            }
        }
    }
}

/// Starts what a sign-in makes due: the autostart apps (each once; the launcher refuses any
/// that is not installed, so only apps the person may start run) and the background services
/// of the apps that may run one (e.g. the Store's check for app updates).
fn sign_in(launcher: &Arc<Launcher>, state: &SessionState) {
    let (apps, services) = launcher.sign_in_due(state);
    for app in apps {
        let _ = launcher.start(&app, Role::Ui, None);
    }
    for app in services {
        let _ = launcher.start(&app, Role::Service, None);
    }
}

/// The daily downloads clean-up for the person in front (their id from `account.users`):
/// only their regular files in the downloads area, once a day while it is switched on.
fn clean(launcher: &Launcher, user: Option<&str>, uids: &BTreeMap<String, u32>) {
    let Some(uid) = user.and_then(|u| uids.get(u).copied()) else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let removed = launcher.clean_downloads_due(uid, now);
    if removed > 0 {
        launcher
            .logger
            .emit(Record::new(Level::Info, "launcher.cleaned").count("files", removed as u64));
    }
}

/// Tells the settings service whose apps run, when that changed (`launcher.owners`).
fn tell_owners(client: &Client, launcher: &Launcher, told: &mut Option<Owners>) {
    let now = launcher.owners();
    if told.as_ref() != Some(&now) && client.publish(&now).is_ok() {
        *told = Some(now);
    }
}

/// Drains a subscription into `take`; `false` when the connection ended (reconnect).
fn drain<T: ultar_bus::Topic>(sub: &Option<TypedSubscription<T>>, mut take: impl FnMut(T)) -> bool {
    let Some(sub) = sub else {
        return true;
    };
    loop {
        match sub.try_recv() {
            Ok(Some(m)) => take(m),
            Ok(None) => return true,
            Err(BusError::Closed) => return false,
            Err(_) => return true,
        }
    }
}

/// Keeps the launcher following the settings and the session at `socket` (again whenever
/// the broker comes back) until `lifecycle` stops.
pub fn serve(socket: PathBuf, launcher: Arc<Launcher>, lifecycle: Lifecycle) {
    while !lifecycle.is_stopping() {
        let mut options = SessionOptions::named("ultar-launcher");
        options.connect_wait = RETRY;
        options.stop = Some(lifecycle.clone());
        let Ok(session) = BusSession::connect(&socket, options) else {
            continue;
        };
        let client = session.client().clone();
        read_start(&client, &launcher);
        let changed = client.subscribe::<Changed>().ok();
        let sessions = client.subscribe::<SessionState>().ok();
        let users = client.subscribe::<LocalUsers>().ok();
        let windows = client.subscribe::<ShellWindows>().ok();
        let mut reports = Reports::follow(&client, &launcher);
        let mut user: Option<String> = None;
        let mut uids: BTreeMap<String, u32> = BTreeMap::new();
        let mut told: Option<Owners> = None;
        while !lifecycle.is_stopping() {
            let alive = drain(&changed, |c| launcher.follow_setting(&c.key, &c.value));
            let alive = drain(&sessions, |s| {
                user = s.user.clone();
                launcher.on_people(&s);
                sign_in(&launcher, &s);
            }) && alive;
            let alive = drain(&windows, |w| launcher.on_shown(w)) && alive;
            tell_owners(&client, &launcher, &mut told);
            let alive = drain(&users, |u| {
                uids = u.users.into_iter().map(|u| (u.name, u.uid)).collect();
            }) && alive;
            let alive = reports.as_mut().is_none_or(|r| r.take(&client, &launcher)) && alive;
            if !alive {
                break;
            }
            clean(&launcher, user.as_deref(), &uids);
            lifecycle.wait_for_timeout(State::Stopping, POLL);
        }
        if reports.is_some() {
            // nobody listens any more: nothing is known, nothing sleeps
            launcher.sleep_forget();
        }
        session.close();
    }
}
