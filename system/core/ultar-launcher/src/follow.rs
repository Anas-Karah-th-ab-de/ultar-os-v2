//! The launcher follows the settings and the session on a bus connection of its own: it
//! reads `apps.default.*`, `apps.autostart` and the downloads clean-up
//! (`storage.clean_downloads`, `_days`) at start, as soon as the settings service answers
//! ([`Unread`]), takes `settings.changed` at runtime
//! ([`crate::defaults`], [`crate::clean`]), starts the autostart apps and the apps' background
//! services once after a sign-in (`session.state`) and once a day cleans the downloads folder,
//! the trash and the caches of the person in front ([`crate::autoclean`]; their id from
//! `account.users`). Where people are told apart ([`crate::people`]) both wait until the
//! person's files are in place and the settings in effect are theirs (`settings.person`): never
//! the list of the person before, never their clean-up in somebody else's folder. The
//! launcher owns the file areas, so this work is its own –
//! the volume service handles untrusted USB file systems and must not reach the areas.
//! From the shell it hears which apps have windows (`shell.windows`: whether an app that ends
//! was closed, [`crate::windows`]); where cells are put to sleep this and `audio.streams` say
//! which ([`crate::sleep`]).
//! Without the bus the launcher still starts apps on request; only the defaults stay at
//! the schema's, no autostart happens and nothing is cleaned.

use crate::clean::{CLEAN_DAYS, CLEAN_DOWNLOADS};
use crate::defaults::AUTOSTART;
use crate::launcher::Launcher;
use crate::sleep::Reports;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::LocalUsers;
use ultar_bus::messages::launcher::{Kind, Role};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, PersonValues};
use ultar_bus::{BusError, Client, ErrorCode, TypedSubscription};
use ultar_service::log::{Level, Record};
use ultar_service::{BusSession, Lifecycle, SessionOptions, State};

/// Pause before the bus is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// How often the topics are looked at while nothing arrives.
const POLL: Duration = Duration::from_millis(200);

/// The followed settings that are still to be read. The settings service starts after the
/// launcher: whoever asked once and went on without an answer kept the schema's defaults for the
/// whole session (a slow start on 2026-12-25: every app in Arabic on a German device), so they
/// are asked for until the service is there.
struct Unread {
    keys: Vec<String>,
    again: Instant,
}

impl Unread {
    fn all() -> Self {
        let fixed = [AUTOSTART, CLEAN_DOWNLOADS, CLEAN_DAYS]
            .into_iter()
            .chain(crate::autoclean::KEYS)
            .chain(crate::look::KEYS)
            .map(str::to_owned);
        Self {
            keys: Kind::ALL.into_iter().map(Kind::key).chain(fixed).collect(),
            again: Instant::now(),
        }
    }

    /// Reads what is left into the launcher; `true` once nothing is. A setting the service does
    /// not give the launcher keeps the schema's default.
    fn read(&mut self, client: &Client, launcher: &Launcher) -> bool {
        while let Some(key) = self.keys.last().cloned() {
            if Instant::now() < self.again {
                return false;
            }
            match client.call(&Get { key: key.clone() }, RETRY) {
                Ok(reply) => {
                    if let Some(value) = reply.value {
                        launcher.follow_setting(&key, &value);
                    }
                }
                Err(BusError::Remote(code)) if !comes_later(code) => {}
                Err(_) => {
                    self.again = Instant::now() + RETRY;
                    return false;
                }
            }
            self.keys.pop();
        }
        true
    }
}

/// Not up yet, more questions than its queue holds (at the start every service asks it) or gone
/// in mid-answer: it is asked again. Any other refusal stays the same.
fn comes_later(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::UnknownService
            | ErrorCode::ServiceBusy
            | ErrorCode::ServiceGone
            | ErrorCode::ServiceDown
    )
}

/// Starts what a sign-in makes due: the autostart apps (each once; the launcher refuses any
/// that is not installed, so only apps the person may start run) and the background services
/// of the apps that may run one (e.g. the Store's check for app updates). Then the person hears
/// what apps from other systems could not save when the device went off ([`crate::unsaved`]).
fn sign_in(launcher: &Arc<Launcher>, state: &SessionState) {
    let (apps, services) = launcher.sign_in_due(state);
    for app in apps {
        let _ = launcher.start(&app, Role::Ui, None);
    }
    for app in services {
        let _ = launcher.start(&app, Role::Service, None);
    }
    launcher.tell_all_unsaved();
}

/// The daily clean-ups for the person in front (their id from `account.users`): only their
/// regular files in the downloads area, what has been in their trash for long and old files in
/// the caches of the apps, each once a day while it is switched on.
fn clean(launcher: &Launcher, user: &str, uids: &BTreeMap<String, u32>, now: u64) {
    let Some(uid) = uids.get(user).copied() else {
        return;
    };
    let removed = launcher.clean_downloads_due(uid, now);
    if removed > 0 {
        launcher
            .logger
            .emit(Record::new(Level::Info, "launcher.cleaned").count("files", removed as u64));
    }
    let (trashed, cached) = launcher.auto_clean_due(uid, now);
    if trashed > 0 || cached > 0 {
        launcher.logger.emit(
            Record::new(Level::Info, "launcher.auto_cleaned")
                .count("trashed", trashed as u64)
                .count("cached_bytes", cached),
        );
    }
}

/// Who is in front, whose values the settings service has in effect, and what is still to do for
/// a sign-in.
#[derive(Default)]
struct Front {
    user: Option<String>,
    values: Option<String>,
    due: Option<SessionState>,
}

impl Front {
    fn session(&mut self, launcher: &Launcher, state: SessionState) {
        if self.user != state.user {
            // somebody left: the next sign-in is a new one, whoever it is
            launcher.sign_in_due(&SessionState::default());
        }
        self.user.clone_from(&state.user);
        self.due = state.user.is_some().then_some(state);
    }

    fn work(&mut self, launcher: &Arc<Launcher>, uids: &BTreeMap<String, u32>, clock: Clock) {
        let Some(user) = self.user.as_deref() else {
            return;
        };
        if !launcher.serves(user, self.values.as_deref()) {
            return;
        }
        if let Some(state) = self.due.take() {
            sign_in(launcher, &state);
        }
        clean(launcher, user, uids, clock());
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

/// Seconds since 1970, as the clean-ups see them.
pub type Clock = fn() -> u64;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Keeps the launcher following the settings and the session at `socket` (again whenever
/// the broker comes back) until `lifecycle` stops.
pub fn serve(socket: PathBuf, launcher: Arc<Launcher>, lifecycle: Lifecycle) {
    serve_by(now, socket, launcher, lifecycle);
}

/// [`serve`] by another clock: a test cannot have a file that came long ago.
pub fn serve_by(clock: Clock, socket: PathBuf, launcher: Arc<Launcher>, lifecycle: Lifecycle) {
    let mut front = Front::default();
    while !lifecycle.is_stopping() {
        let mut options = SessionOptions::named("ultar-launcher");
        options.connect_wait = RETRY;
        options.stop = Some(lifecycle.clone());
        let Ok(session) = BusSession::connect(&socket, options) else {
            continue;
        };
        let client = session.client().clone();
        // (first the topics: a change while the values are read is not lost)
        let changed = client.subscribe::<Changed>().ok();
        let values = client.subscribe::<PersonValues>().ok();
        let mut unread = Unread::all();
        let sessions = client.subscribe::<SessionState>().ok();
        let users = client.subscribe::<LocalUsers>().ok();
        let mut reports = Reports::follow(&client, &launcher);
        front.values = None;
        let mut uids: BTreeMap<String, u32> = BTreeMap::new();
        while !lifecycle.is_stopping() {
            let read = unread.read(&client, &launcher);
            // whose values these are is said after the last change: read before the changes,
            // so that every one of them is taken when it counts
            let alive = drain(&values, |v| front.values = v.user);
            let alive = drain(&changed, |c| launcher.follow_setting(&c.key, &c.value)) && alive;
            let alive = drain(&sessions, |s| front.session(&launcher, s)) && alive;
            let alive = drain(&users, |u| {
                uids = u.users.into_iter().map(|u| (u.name, u.uid)).collect();
            }) && alive;
            let alive = reports.take(&client, &launcher) && alive;
            if !alive {
                break;
            }
            if read {
                front.work(&launcher, &uids, clock);
            }
            lifecycle.wait_for_timeout(State::Stopping, POLL);
        }
        // nobody listens any more: nothing is known, nothing sleeps
        launcher.sleep_forget();
        session.close();
    }
}
