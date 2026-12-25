//! Watching for app updates while the Store window is closed: what is pending, what may be
//! installed by itself, and what the person is told. Pure decisions – the background service
//! ([`crate::service`]) does the I/O around them.
//!
//! [`Watcher::look`] is one check; [`Desk`] is the system around it (the launcher's list, the
//! notification service).
//!
//! * an update is **pending** when the catalogue offers a newer version of an installed app
//!   and this source can deliver the package; for an app the person took back to the version
//!   before, only one newer than the version they left (OFFEN-PLAN 2.13);
//! * with `updates.auto_apps` on, inside the install window and on an allowed connection,
//!   pending updates are installed – except for apps that **run right now** (nobody's work
//!   is interrupted; they follow when the app was closed);
//! * with `updates.notify` on, one notification says how many updates wait. It is posted
//!   once per set of updates (the set's [`stamp`] is remembered), not on every check;
//! * an update never touches what the person saved in an app: the launcher replaces only the
//!   app's program directory, its data area stays (the notification says so).
//!
//! The texts are keys of the shell's catalogue (`desk.note.apps.*`); the shell renders them.

use crate::action::{Command, StoreEvent};
use crate::backend::Backend;
use crate::settings::AppUpdateSettings;
use crate::state::{InstalledApp, Store};
use std::collections::BTreeSet;

/// The Store's app id (the launcher's name for it; the service never waits for itself).
pub const OWN_APP: &str = "store";
/// Sender name shown with the notifications.
pub const APP_ID: &str = "org.ultar.store";
/// Title: updates wait (`{arg0}`: how many).
pub const AVAILABLE_KEY: &str = "desk.note.apps.available";
/// Title: updates were installed (`{arg0}`: how many).
pub const UPDATED_KEY: &str = "desk.note.apps.updated";
/// Body of both: the data in the apps stays.
pub const KEEP_DATA_KEY: &str = "desk.note.apps.keep-data";
/// Label of the button that opens the Store's Updates page.
pub const SHOW_KEY: &str = "desk.note.apps.show";
/// Id of that button.
pub const SHOW_ACTION: &str = "show";
/// Label of the button that puts the notification away until the next set of updates.
pub const LATER_KEY: &str = "desk.note.apps.later";
/// Id of that button: the notification goes, nothing else happens.
pub const LATER_ACTION: &str = "later";
/// Label of the button that installs the waiting updates without opening the Store.
pub const UPDATE_KEY: &str = "desk.note.apps.update";
/// Id of that button (board *CompactUpdateNotice*).
pub const UPDATE_ACTION: &str = "update";
/// What the button opens.
pub const UPDATES_URI: &str = "store://updates";

/// One update that waits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pending {
    /// App id.
    pub id: String,
    /// The version the catalogue offers.
    pub version: String,
}

/// The updates the loaded catalogue offers for installed apps and can deliver, by id.
pub fn pending(store: &Store) -> Vec<Pending> {
    let mut list: Vec<Pending> = store
        .apps()
        .iter()
        .filter(|a| store.update_available(&a.id) && store.package_path(&a.id).is_some())
        .map(|a| Pending {
            id: a.id.clone(),
            version: a.version.clone().unwrap_or_default(),
        })
        .collect();
    list.sort();
    list
}

/// A short text that names exactly this set of updates (`id@version` per line).
pub fn stamp(pending: &[Pending]) -> String {
    pending
        .iter()
        .map(|p| format!("{}@{}\n", p.id, p.version))
        .collect()
}

/// What the service knows when it decides.
#[derive(Debug, Clone, Copy)]
pub struct Round<'a> {
    /// The updates that wait.
    pub pending: &'a [Pending],
    /// Apps with a running instance.
    pub running: &'a BTreeSet<String>,
    /// The Store's window is open (it shows and installs updates itself).
    pub store_open: bool,
    /// The person's settings.
    pub settings: &'a AppUpdateSettings,
    /// The install window is open and the connection allowed.
    pub allowed: bool,
}

impl Round<'_> {
    /// The apps to update now by itself: none while the Store is open, automatic updates are
    /// off or not allowed right now; never an app that runs.
    pub fn install_now(&self) -> Vec<String> {
        if self.store_open || !self.settings.auto_apps || !self.allowed {
            return Vec::new();
        }
        self.pending
            .iter()
            .filter(|p| !self.running.contains(&p.id))
            .map(|p| p.id.clone())
            .collect()
    }
}

/// How many updates to announce: the ones that still wait, when notifications are on, the
/// Store is closed and this set was not announced before (`notified`: its last [`stamp`]).
pub fn announce(remaining: &[Pending], notified: &str, notify: bool, store_open: bool) -> usize {
    if !notify || store_open || remaining.is_empty() || stamp(remaining) == notified {
        return 0;
    }
    remaining.len()
}

/// What the person is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// This many updates wait (with the button that opens the Updates page).
    Available(usize),
    /// This many apps were updated by itself.
    Updated(usize),
}

/// What the launcher says about the apps right now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apps {
    /// The installed apps.
    pub installed: Vec<InstalledApp>,
    /// Apps with a running instance (the Store only when its window is open).
    pub running: BTreeSet<String>,
    /// The Store's window is open.
    pub store_open: bool,
}

/// The system around the watcher (the bus in production, a script in tests).
pub trait Desk {
    /// The installed apps and what runs; `None`: the launcher did not answer.
    fn apps(&self) -> Option<Apps>;
    /// Shows `note`; false when it could not be posted (it is tried again next time).
    fn tell(&self, note: Note) -> bool;
    /// The version `app` was taken back from by the person, while that is the last thing that
    /// happened to it (`launcher.history`).
    fn held(&self, _app: &str) -> Option<String> {
        None
    }
}

/// What one look did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    /// Apps updated by itself.
    pub updated: Vec<String>,
    /// Updates that still wait.
    pub waiting: usize,
    /// The Store itself was updated: the service ends so that the new version starts.
    pub restart: bool,
}

/// The background check: keeps the catalogue it loaded and the set it announced last.
pub struct Watcher {
    store: Store,
    notified: String,
}

impl Watcher {
    /// A watcher that announced the set `notified` (its [`stamp`]) before.
    pub fn new(notified: String) -> Self {
        Self {
            store: Store::new(),
            notified,
        }
    }

    /// The [`stamp`] of the set announced last (kept across restarts by the service).
    pub fn notified(&self) -> &str {
        &self.notified
    }

    /// Whether a catalogue is loaded.
    pub fn has_catalog(&self) -> bool {
        self.store.has_catalog()
    }

    /// The catalogue loaded last.
    pub fn catalog(&self) -> Option<&crate::catalog::Catalog> {
        self.store.catalog.data.as_ref()
    }

    fn feed(&mut self, backend: &dyn Backend, cmd: Command) {
        let mut events = Vec::new();
        backend.run(cmd, &mut |ev| events.push(ev));
        for ev in events {
            // the model's follow-up commands belong to the window; the watcher asks itself
            let _ = self.store.event(ev);
        }
    }

    /// The updates that wait now, without what the person went back from.
    fn waiting(&mut self, desk: &dyn Desk) -> Vec<Pending> {
        self.store.page.held.clear();
        let offered = pending(&self.store);
        let left = |p: &Pending| Some((p.id.clone(), desk.held(&p.id)?));
        self.store.page.held = offered.iter().filter_map(left).collect();
        pending(&self.store)
    }

    fn install(&mut self, backend: &dyn Backend, app: &str) -> bool {
        let Some(path) = self.store.package_path(app) else {
            return false;
        };
        let mut done = false;
        let cmd = Command::Install {
            app: app.to_owned(),
            path,
            catalog_permissions: self.store.catalog_permissions(app),
            needs: self.store.entry(app).and_then(|e| e.size_installed),
        };
        backend.run(cmd, &mut |ev| {
            if let StoreEvent::OperationDone { result, .. } = ev {
                done = result.is_ok();
            }
        });
        done
    }

    /// One look: load the catalogue when `fetch` says so (or none is loaded), update what may
    /// be updated by itself, announce what still waits. `allowed`: the install window is open
    /// and the connection allowed.
    pub fn look(
        &mut self,
        backend: &dyn Backend,
        desk: &dyn Desk,
        settings: &AppUpdateSettings,
        allowed: bool,
        fetch: bool,
    ) -> Looked {
        if fetch || !self.has_catalog() {
            self.feed(backend, Command::ReloadCatalog);
        }
        let Some(apps) = desk.apps() else {
            return Looked::default();
        };
        if !self.has_catalog() {
            return Looked::default();
        }
        self.store.installed = apps.installed.clone();
        let before = self.waiting(desk);
        let round = Round {
            pending: &before,
            running: &apps.running,
            store_open: apps.store_open,
            settings,
            allowed,
        };
        let mut updated = Vec::new();
        for app in round.install_now() {
            if self.install(backend, &app) {
                updated.push(app);
            }
        }
        // what the launcher says now is what counts, not what the installs answered
        if !updated.is_empty() {
            if let Some(now) = desk.apps() {
                self.store.installed = now.installed;
            }
            if settings.notify {
                desk.tell(Note::Updated(updated.len()));
            }
        }
        let remaining = self.waiting(desk);
        let count = announce(&remaining, &self.notified, settings.notify, apps.store_open);
        if count > 0 && desk.tell(Note::Available(count)) {
            self.notified = stamp(&remaining);
        }
        if remaining.is_empty() {
            self.notified.clear();
        }
        Looked {
            restart: updated.iter().any(|a| a == OWN_APP),
            updated,
            waiting: remaining.len(),
        }
    }
}

impl Watcher {
    /// "Update" in the notification (board *CompactUpdateNotice*, OFFEN-PLAN 2.14): installs
    /// the waiting updates now, without the Store's window – the same set and the same way as
    /// its "Update all": only what this source can deliver, never a runtime component (an
    /// administrator confirms those on its page), each through `launcher.install` with the
    /// catalogue's permissions, so the launcher verifies the package and asks for new
    /// permissions as it does for the window. Says what was done; what failed is announced
    /// again.
    pub fn update_now(&mut self, backend: &dyn Backend, desk: &dyn Desk) -> Looked {
        if !self.has_catalog() {
            self.feed(backend, Command::ReloadCatalog);
        }
        let Some(apps) = desk.apps().filter(|_| self.has_catalog()) else {
            return Looked::default();
        };
        self.store.installed = apps.installed;
        let waiting = self.waiting(desk);
        let wanted: Vec<String> = waiting
            .into_iter()
            .filter(|p| !self.store.is_component(&p.id))
            .map(|p| p.id)
            .collect();
        let mut updated = Vec::new();
        for app in wanted {
            if self.install(backend, &app) {
                updated.push(app);
            }
        }
        if let Some(now) = desk.apps() {
            self.store.installed = now.installed;
        }
        if !updated.is_empty() {
            desk.tell(Note::Updated(updated.len()));
        }
        let remaining = self.waiting(desk);
        // what is left is news again (the person pressed the button for all of it)
        self.notified.clear();
        if !remaining.is_empty() && desk.tell(Note::Available(remaining.len())) {
            self.notified = stamp(&remaining);
        }
        Looked {
            restart: updated.iter().any(|a| a == OWN_APP),
            updated,
            waiting: remaining.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, version: &str) -> Pending {
        Pending {
            id: id.into(),
            version: version.into(),
        }
    }

    fn round<'a>(
        pending: &'a [Pending],
        running: &'a BTreeSet<String>,
        settings: &'a AppUpdateSettings,
    ) -> Round<'a> {
        Round {
            pending,
            running,
            store_open: false,
            settings,
            allowed: true,
        }
    }

    #[test]
    fn automatic_updates_skip_running_apps() {
        let pending = [p("doc", "0.9.0"), p("sheet", "0.9.0")];
        let running: BTreeSet<String> = ["sheet".to_owned()].into();
        let settings = AppUpdateSettings::default();
        let r = round(&pending, &running, &settings);
        assert_eq!(r.install_now(), ["doc"]);
    }

    #[test]
    fn nothing_installs_by_itself_when_off_closed_window_or_store_open() {
        let pending = [p("doc", "0.9.0")];
        let running = BTreeSet::new();
        let on = AppUpdateSettings::default();
        let off = AppUpdateSettings {
            auto_apps: false,
            ..AppUpdateSettings::default()
        };
        assert!(round(&pending, &running, &off).install_now().is_empty());
        let outside = Round {
            allowed: false,
            ..round(&pending, &running, &on)
        };
        assert!(outside.install_now().is_empty());
        let open = Round {
            store_open: true,
            ..round(&pending, &running, &on)
        };
        assert!(open.install_now().is_empty());
    }

    #[test]
    fn a_set_of_updates_is_announced_once() {
        let first = [p("doc", "0.9.0")];
        assert_eq!(announce(&first, "", true, false), 1);
        let told = stamp(&first);
        assert_eq!(announce(&first, &told, true, false), 0, "not again");
        let more = [p("doc", "0.9.0"), p("pdf", "0.2.0")];
        assert_eq!(announce(&more, &told, true, false), 2, "a new set is news");
        let newer = [p("doc", "0.9.1")];
        assert_eq!(
            announce(&newer, &told, true, false),
            1,
            "a newer version too"
        );
    }

    #[test]
    fn nothing_is_announced_when_off_open_or_empty() {
        let one = [p("doc", "0.9.0")];
        assert_eq!(announce(&one, "", false, false), 0, "updates.notify off");
        assert_eq!(announce(&one, "", true, true), 0, "the Store shows it");
        assert_eq!(announce(&[], "x", true, false), 0);
    }
}
