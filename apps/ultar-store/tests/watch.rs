//! The background check for app updates (`src/watch.rs`) over a scripted backend and a
//! scripted desk: what is installed by itself, what is announced, and that nothing happens
//! twice or while the person works in an app.

mod common;

use std::cell::RefCell;
use std::collections::BTreeSet;
use ultar_store::action::Command;
use ultar_store::error::{BackendError, StoreError};
use ultar_store::scripted::ScriptedBackend;
use ultar_store::settings::AppUpdateSettings;
use ultar_store::state::InstalledApp;
use ultar_store::watch::{Apps, Desk, Note, Watcher};

/// What a package weighs in the catalogue of these tests.
const WEIGHT: u64 = 4_000_000;

/// The built-in catalogue offering version 2.0.0 of the office tools and the coder.
fn backend() -> ScriptedBackend {
    let mut loaded = common::loaded_from_asset();
    for app in &mut loaded.catalog.apps {
        if app.id == "km-office" || app.id == "coder" {
            app.version = Some("2.0.0".into());
            app.size_download = Some(WEIGHT);
        }
    }
    ScriptedBackend::with_catalog(Ok(loaded))
}

fn app(id: &str, version: &str) -> InstalledApp {
    InstalledApp {
        id: id.into(),
        version: version.into(),
        size: None,
        last_used_ms: None,
    }
}

/// The desk: the launcher's answer (versions follow the installs the backend saw) and the
/// notes told.
struct FakeDesk<'a> {
    backend: &'a ScriptedBackend,
    failing: BTreeSet<String>,
    running: BTreeSet<String>,
    store_open: bool,
    told: RefCell<Vec<Note>>,
    post_fails: bool,
    /// The app the person took back, and the version they left.
    left: Option<(&'static str, &'static str)>,
}

impl<'a> FakeDesk<'a> {
    fn new(backend: &'a ScriptedBackend) -> Self {
        Self {
            backend,
            failing: BTreeSet::new(),
            running: BTreeSet::new(),
            store_open: false,
            told: RefCell::new(Vec::new()),
            post_fails: false,
            left: None,
        }
    }

    fn installs(&self) -> Vec<String> {
        self.backend
            .seen()
            .into_iter()
            .filter_map(|c| match c {
                Command::Install { app, .. } => Some(app),
                _ => None,
            })
            .collect()
    }
}

impl Desk for FakeDesk<'_> {
    fn apps(&self) -> Option<Apps> {
        let done = self.installs();
        let version = |id: &str| {
            if done.iter().any(|a| a == id) && !self.failing.contains(id) {
                "2.0.0"
            } else {
                "1.0.0"
            }
        };
        Some(Apps {
            installed: ["km-office", "coder", "media"]
                .iter()
                .map(|id| app(id, version(id)))
                .collect(),
            running: self.running.clone(),
            store_open: self.store_open,
        })
    }

    fn tell(&self, note: Note) -> bool {
        if self.post_fails {
            return false;
        }
        self.told.borrow_mut().push(note);
        true
    }

    fn held(&self, app: &str) -> Option<String> {
        let left = self.left.filter(|(id, _)| *id == app);
        left.map(|(_, version)| version.to_owned())
    }
}

fn manual() -> AppUpdateSettings {
    AppUpdateSettings {
        auto_apps: false,
        ..AppUpdateSettings::default()
    }
}

#[test]
fn waiting_updates_are_announced_once_and_nothing_is_installed() {
    let be = backend();
    let desk = FakeDesk::new(&be);
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &manual(), true, true);
    assert_eq!(looked.waiting, 2);
    assert!(looked.updated.is_empty() && desk.installs().is_empty());
    assert_eq!(*desk.told.borrow(), [Note::Available(2)]);
    // the next looks say nothing new …
    watcher.look(&be, &desk, &manual(), true, false);
    watcher.look(&be, &desk, &manual(), true, true);
    assert_eq!(desk.told.borrow().len(), 1);
    // … also after a restart of the service (it remembers the set)
    let mut again = Watcher::new(watcher.notified().to_owned());
    again.look(&be, &desk, &manual(), true, true);
    assert_eq!(desk.told.borrow().len(), 1);
}

/// OFFEN-PLAN 2.13: the version the person went back from is neither installed at night nor
/// announced nor taken along by "Update" in the notification; a newer one is.
#[test]
fn what_the_person_went_back_from_waits_for_a_newer_version() {
    let be = backend();
    for (left, waits) in [("2.0.0", false), ("1.9.0", true)] {
        let mut desk = FakeDesk::new(&be);
        desk.left = Some(("coder", left));
        let mut watcher = Watcher::new(String::new());
        let looked = watcher.look(&be, &desk, &manual(), true, true);
        assert_eq!(looked.waiting, 1 + usize::from(waits), "{left}");
    }
    let mut desk = FakeDesk::new(&be);
    desk.left = Some(("coder", "2.0.0"));
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, true);
    assert_eq!(looked.updated, ["km-office"], "the night");
    assert_eq!(*desk.told.borrow(), [Note::Updated(1)], "nothing waits");
    let looked = watcher.update_now(&be, &desk);
    assert!(looked.updated.is_empty(), "the button");
}

#[test]
fn automatic_updates_install_what_does_not_run_and_announce_the_rest() {
    let be = backend();
    let mut desk = FakeDesk::new(&be);
    desk.running.insert("coder".into());
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, true);
    assert_eq!(looked.updated, ["km-office"]);
    assert_eq!(
        desk.installs(),
        ["km-office"],
        "the running app is left alone"
    );
    assert_eq!(looked.waiting, 1);
    assert_eq!(*desk.told.borrow(), [Note::Updated(1), Note::Available(1)]);
    assert!(!looked.restart);
    // the app was closed: it follows at the next look, and nothing waits any more
    desk.running.clear();
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, false);
    assert_eq!(looked.updated, ["coder"]);
    assert_eq!(looked.waiting, 0);
    assert_eq!(watcher.notified(), "");
}

#[test]
fn outside_the_window_updates_wait_and_are_only_announced() {
    let be = backend();
    let desk = FakeDesk::new(&be);
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), false, true);
    assert!(desk.installs().is_empty());
    assert_eq!(looked.waiting, 2);
    assert_eq!(*desk.told.borrow(), [Note::Available(2)]);
}

#[test]
fn a_failed_update_is_not_reported_as_done() {
    let be = backend();
    be.installs(
        "km-office",
        Err(StoreError::Backend(BackendError::PackageRefused)),
    );
    let mut desk = FakeDesk::new(&be);
    desk.failing.insert("km-office".into());
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, true);
    assert_eq!(looked.updated, ["coder"]);
    assert_eq!(looked.waiting, 1, "the refused one still waits");
    assert_eq!(*desk.told.borrow(), [Note::Updated(1), Note::Available(1)]);
}

#[test]
fn the_open_store_and_switched_off_notes_stay_quiet() {
    let be = backend();
    let mut desk = FakeDesk::new(&be);
    desk.store_open = true;
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, true);
    assert!(looked.updated.is_empty() && desk.told.borrow().is_empty());
    desk.store_open = false;
    let quiet = AppUpdateSettings {
        notify: false,
        ..manual()
    };
    watcher.look(&be, &desk, &quiet, true, false);
    assert!(desk.told.borrow().is_empty(), "updates.notify is off");
}

#[test]
fn a_note_that_could_not_be_posted_is_tried_again() {
    let be = backend();
    let mut desk = FakeDesk::new(&be);
    desk.post_fails = true;
    let mut watcher = Watcher::new(String::new());
    watcher.look(&be, &desk, &manual(), true, true);
    assert_eq!(watcher.notified(), "");
    desk.post_fails = false;
    watcher.look(&be, &desk, &manual(), true, false);
    assert_eq!(*desk.told.borrow(), [Note::Available(2)]);
}

#[test]
fn without_a_catalogue_nothing_is_claimed() {
    let be = ScriptedBackend::empty();
    let desk = FakeDesk::new(&be);
    let mut watcher = Watcher::new(String::new());
    let looked = watcher.look(&be, &desk, &AppUpdateSettings::default(), true, true);
    assert_eq!(looked, Default::default());
    assert!(desk.told.borrow().is_empty());
}

/// "Update" in the notification (board *CompactUpdateNotice*, OFFEN-PLAN 2.14): the waiting
/// updates are installed without the window, with the catalogue's permissions as "Update all"
/// in the Store, also for an app that runs (the person asked for it; the launcher decides), and
/// "updated" is said. With manual updates and outside the window too – the button is the
/// person's own decision.
#[test]
fn update_in_the_notification_installs_what_waits_as_the_store_does() {
    let be = backend();
    let mut desk = FakeDesk::new(&be);
    desk.running.insert("coder".into());
    let mut watcher = Watcher::new(String::new());
    watcher.look(&be, &desk, &manual(), false, true);
    assert_eq!(*desk.told.borrow(), [Note::Available(2)]);
    assert!(
        desk.installs().is_empty(),
        "counter-check: nothing by itself"
    );
    let done = watcher.update_now(&be, &desk);
    assert_eq!(done.updated, ["coder", "km-office"]);
    assert_eq!(done.waiting, 0);
    assert_eq!(desk.installs(), ["coder", "km-office"]);
    assert_eq!(
        *desk.told.borrow(),
        [Note::Available(2), Note::Updated(2)],
        "nothing waits any more"
    );
    // the same command as the window's: the catalogue's permissions go to the launcher, and
    // there is room at least for the package before it is loaded (OFFEN-PLAN 2.6a)
    let as_the_window = be.seen().into_iter().all(|c| match c {
        Command::Install {
            catalog_permissions,
            needs,
            ..
        } => catalog_permissions.is_some() && needs == Some(WEIGHT),
        _ => true,
    });
    assert!(as_the_window, "{:?}", be.seen());
    assert_eq!(watcher.notified(), "");
}

#[test]
fn counter_check_a_refused_update_from_the_notification_waits_and_is_said_again() {
    let be = backend();
    be.installs(
        "km-office",
        Err(StoreError::Backend(BackendError::PackageRefused)),
    );
    let mut desk = FakeDesk::new(&be);
    desk.failing.insert("km-office".into());
    let mut watcher = Watcher::new(String::new());
    watcher.look(&be, &desk, &manual(), true, true);
    let done = watcher.update_now(&be, &desk);
    assert_eq!(done.updated, ["coder"]);
    assert_eq!(done.waiting, 1);
    assert_eq!(
        *desk.told.borrow(),
        [Note::Available(2), Note::Updated(1), Note::Available(1)]
    );
    // without a catalogue nothing is installed and nothing claimed
    let empty = ScriptedBackend::empty();
    let quiet = FakeDesk::new(&empty);
    assert_eq!(
        Watcher::new(String::new()).update_now(&empty, &quiet),
        Default::default()
    );
    assert!(quiet.told.borrow().is_empty());
}
