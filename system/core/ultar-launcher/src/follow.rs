//! The launcher follows the settings and the session on a bus connection of its own: it
//! reads `apps.default.*`, `apps.autostart` and the downloads clean-up
//! (`storage.clean_downloads`, `_days`) at start, takes `settings.changed` at runtime
//! ([`crate::defaults`], [`crate::clean`]), starts the autostart apps and the apps' background
//! services once after a sign-in (`session.state`) and once a day cleans the downloads folder,
//! the trash and the caches of the person in front ([`crate::autoclean`]; their id from
//! `account.users`). Where people are told apart ([`crate::people`]) both wait until the
//! person's files are in place and the settings in effect are theirs (`settings.person`): never
//! the list of the person before, never their clean-up in somebody else's folder. The
//! launcher owns the file areas, so this work is its own –
//! the volume service handles untrusted USB file systems and must not reach the areas.
//! Where cells are put to sleep it also takes the two reports the light sleep needs
//! (`shell.windows`, `audio.streams`: [`crate::sleep`]).
//! Without the bus the launcher still starts apps on request; only the defaults stay at
//! the schema's, no autostart happens and nothing is cleaned. A settings service that comes up
//! after the launcher is asked until it answered ([`Unread`]).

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

/// How long what a sign-in makes due waits for the settings.
const PATIENCE: Duration = Duration::from_secs(20);

/// The followed settings that are still to be read. The settings service and the launcher start
/// side by side: one that comes up later is asked again every second – asked only once, every
/// app opened in the schema's language and look, and no app of the sign-in started, until the
/// person changed something (VM with the device's package, 25.12.2026).
struct Unread {
    keys: Vec<String>,
    since: Instant,
    next: Instant,
}

impl Unread {
    fn all() -> Unread {
        let keys = [AUTOSTART, CLEAN_DOWNLOADS, CLEAN_DAYS]
            .into_iter()
            .chain(crate::autoclean::KEYS)
            .chain(crate::look::KEYS);
        let kinds = Kind::ALL.into_iter().map(|kind| kind.key());
        let now = Instant::now();
        Unread {
            keys: keys.map(str::to_owned).chain(kinds).collect(),
            since: now,
            next: now,
        }
    }

    /// Asks for the rest into the launcher, until the settings service does not answer.
    fn read(&mut self, client: &Client, launcher: &Launcher) {
        if self.next > Instant::now() {
            return;
        }
        while let Some(key) = self.keys.last().cloned() {
            match client.call(&Get { key: key.clone() }, RETRY) {
                Ok(reply) => {
                    if let Some(value) = reply.value {
                        launcher.follow_setting(&key, &value);
                    }
                }
                Err(BusError::Remote(code)) if !comes_later(code) => {}
                Err(_) => break,
            }
            self.keys.pop();
        }
        self.next = Instant::now() + RETRY;
    }

    /// Everything is read, or it took so long that the launcher goes on without it.
    fn over(&self) -> bool {
        self.keys.is_empty() || self.since.elapsed() > PATIENCE
    }
}

/// The answer says that nobody answers yet; any other refusal stays the same when asked again
/// (the schema's default stays for that key).
fn comes_later(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::UnknownService | ErrorCode::ServiceBusy | ErrorCode::ServiceGone
    )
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

/// The daily clean-ups for the person in front (their id from `account.users`): only their
/// regular files in the downloads area, what has been in their trash for long and old files in
/// the caches of the apps, each once a day while it is switched on.
fn clean(launcher: &Launcher, user: &str, uids: &BTreeMap<String, u32>) {
    let Some(uid) = uids.get(user).copied() else {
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

    fn work(&mut self, launcher: &Arc<Launcher>, uids: &BTreeMap<String, u32>) {
        let Some(user) = self.user.as_deref() else {
            return;
        };
        if !launcher.serves(user, self.values.as_deref()) {
            return;
        }
        if let Some(state) = self.due.take() {
            sign_in(launcher, &state);
        }
        clean(launcher, user, uids);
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
        unread.read(&client, &launcher);
        let sessions = client.subscribe::<SessionState>().ok();
        let users = client.subscribe::<LocalUsers>().ok();
        let mut reports = Reports::follow(&client, &launcher);
        front.values = None;
        let mut uids: BTreeMap<String, u32> = BTreeMap::new();
        while !lifecycle.is_stopping() {
            // whose values these are is said after the last change: read before the changes,
            // so that every one of them is taken when it counts
            let alive = drain(&values, |v| front.values = v.user);
            let alive = drain(&changed, |c| launcher.follow_setting(&c.key, &c.value)) && alive;
            let alive = drain(&sessions, |s| front.session(&launcher, s)) && alive;
            let alive = drain(&users, |u| {
                uids = u.users.into_iter().map(|u| (u.name, u.uid)).collect();
            }) && alive;
            let alive = reports.as_mut().is_none_or(|r| r.take(&client, &launcher)) && alive;
            if !alive {
                break;
            }
            unread.read(&client, &launcher);
            if unread.over() {
                front.work(&launcher, &uids);
            }
            lifecycle.wait_for_timeout(State::Stopping, POLL);
        }
        if reports.is_some() {
            // nobody listens any more: nothing is known, nothing sleeps
            launcher.sleep_forget();
        }
        session.close();
    }
}
