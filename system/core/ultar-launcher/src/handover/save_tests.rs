//! The launcher's timer and a cell that brings a file back while the device goes off.

use super::*;
use crate::appid::AppId;
use crate::config::Config;
use crate::instances::{Instance, Key, SAVING};
use crate::launcher::Launcher;
use crate::platform::Platform;
use std::sync::Arc;
use ultar_bus::messages::launcher::{InstanceState, Role};
use ultar_service::log::Logger;

const OFFICE: &str = "foreign.deb-office";
/// `stop_grace_ms` of these tests.
const GRACE: Duration = Duration::from_millis(500);
const SECOND: Duration = Duration::from_secs(1);

/// A launcher without processes that goes off now; one window of [`OFFICE`] was open.
fn going_off(tag: &str) -> (Arc<Launcher>, Key, Instant) {
    let dir = std::env::temp_dir().join(format!("ulaunch-saves-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.display();
    let config = Config::parse(&format!(
        "uid_first = 20000\nuid_last = 20063\nstop_grace_ms = 500\n[paths]\n\
         state_dir = \"{d}/state\"\ndata_root = \"{d}/data\"\ncell_root = \"{d}/cells\"\n\
         system_keys = \"{d}/keys\"\nstore_keys = \"{d}/keys\"\n"
    ));
    let platform = Platform::from_probe(None, None, 1000, false);
    let launcher = Launcher::open(config.unwrap(), platform, "/x".into(), Logger::discard());
    let _ = std::fs::remove_dir_all(&dir);
    let (launcher, key) = (launcher.unwrap(), (AppId::new(OFFICE).unwrap(), Role::Ui));
    let mut window = Instance::new(1, None);
    window.state = InstanceState::Running;
    lock(&launcher.core).instances.insert(key.clone(), window);
    launcher.shutdown();
    (launcher, key, Instant::now())
}

/// `app` begins to save into a file of the person and does not end it.
fn begin(launcher: &Launcher, app: &str) {
    lock(&launcher.handover.saves).open.push(Saving {
        caller: format!("app.{app}"),
        ticket: 1,
        place: Place::parse("files://documents/a.odt", Path::new("/areas")).unwrap(),
    });
}

/// How far the stop of `key` is after the timer looked at `now` (1: the cell is ended).
fn step(launcher: &Launcher, key: &Key, now: Instant) -> u8 {
    let (restarts, _due) = std::sync::mpsc::channel();
    launcher.tick(now, &restarts);
    lock(&launcher.core).instances[key].leave.step
}

#[test]
fn a_cell_is_not_ended_while_it_saves_into_the_persons_file() {
    let (launcher, key, now) = going_off("saves");
    begin(&launcher, OFFICE);
    assert_eq!(step(&launcher, &key, now + GRACE), 0);
    assert_eq!(step(&launcher, &key, now + 50 * SECOND), 0);
    // that one is done, and the next file may follow within a second
    let mut saves = lock(&launcher.handover.saves);
    saves.open.clear();
    saves.ended = vec![(format!("app.{OFFICE}"), now + 50 * SECOND)];
    drop(saves);
    assert_eq!(step(&launcher, &key, now + 50 * SECOND + GRACE), 0);
    assert_eq!(step(&launcher, &key, now + 52 * SECOND), 1);
}

#[test]
fn nothing_else_holds_the_device_up_and_no_save_longer_than_a_minute() {
    let (launcher, key, now) = going_off("idle");
    assert_eq!(step(&launcher, &key, now + GRACE), 1);
    let (launcher, key, now) = going_off("another");
    begin(&launcher, "foreign.deb-another");
    assert_eq!(step(&launcher, &key, now + GRACE), 1);
    let (launcher, key, now) = going_off("endless");
    begin(&launcher, OFFICE);
    assert_eq!(step(&launcher, &key, now + SAVING - SECOND), 0);
    assert_eq!(step(&launcher, &key, now + SAVING), 1);
}
