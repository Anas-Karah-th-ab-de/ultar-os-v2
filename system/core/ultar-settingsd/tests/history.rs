//! S17 "What changed?" (UI plan L6a): settingsd keeps every change with its time, who made
//! it and the value before, and takes one back – with the caller's rights, and never over a
//! newer change.

mod common;

use common::{Rig, WAIT};
use ultar_bus::messages::settings::{Get, Reset, Set, SettingValue};
use ultar_bus::messages::settings_history::{Cause, History, Undo, UndoOutcome};
use ultar_bus::{BusError, Client, ErrorCode};

fn text(value: &str) -> SettingValue {
    SettingValue::Text(value.into())
}

fn set(client: &Client, key: &str, value: SettingValue) -> bool {
    let call = Set {
        key: key.into(),
        value,
    };
    client.call(&call, WAIT).unwrap().changed
}

fn get(client: &Client, key: &str) -> SettingValue {
    client
        .call(&Get { key: key.into() }, WAIT)
        .unwrap()
        .value
        .unwrap()
}

#[test]
fn s17_changes_are_kept_and_one_is_taken_back() {
    let rig = Rig::new("svc-history");
    let _server = rig.start();
    let person = rig.client("app.settings");
    let game = rig.client("app.game");
    assert!(person.call(&History {}, WAIT).unwrap().entries.is_empty());

    assert!(set(&person, "appearance.theme", text("light")));
    assert!(
        !set(&person, "appearance.theme", text("light")),
        "no change, no entry"
    );
    assert!(set(&game, "appearance.theme", text("dark")));
    let reset = Reset {
        key: "appearance.theme".into(),
    };
    assert!(
        !game.call(&reset, WAIT).unwrap().changed,
        "dark is the default"
    );

    let entries = person.call(&History {}, WAIT).unwrap().entries;
    assert_eq!(entries.len(), 2);
    let (newest, first) = (&entries[0], &entries[1]);
    assert_eq!(
        (newest.by.as_str(), Cause::of(&newest.by)),
        ("app.game", Cause::App)
    );
    assert_eq!(
        (first.by.as_str(), Cause::of(&first.by)),
        ("app.settings", Cause::Person)
    );
    assert_eq!(
        (first.old.clone(), first.new.clone()),
        (text("dark"), text("light"))
    );
    assert!(first.at > 1_700_000_000 && newest.id > first.id);

    // The first change was overtaken by the game's: undoing it would lose that one.
    let stale = person.call(&Undo { id: first.id }, WAIT).unwrap();
    assert_eq!(stale.outcome, UndoOutcome::Stale);
    assert_eq!(get(&person, "appearance.theme"), text("dark"));
    // Taking back the newest one sets "light" again and is kept as a change of its own.
    let done = person.call(&Undo { id: newest.id }, WAIT).unwrap();
    assert_eq!(done.outcome, UndoOutcome::Done);
    assert_eq!(get(&person, "appearance.theme"), text("light"));
    let entries = person.call(&History {}, WAIT).unwrap().entries;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].by, "app.settings");
    assert_eq!(entries[0].new, text("light"));
    let unknown = person.call(&Undo { id: 999 }, WAIT).unwrap();
    assert_eq!(unknown.outcome, UndoOutcome::Unknown);

    // Only who may call it reads or undoes the history (bus policy).
    let viewer = rig.client("app.viewer");
    match viewer.call(&History {}, WAIT) {
        Err(BusError::Remote(code)) => assert_eq!(code, ErrorCode::PermissionDenied),
        other => panic!("{other:?}"),
    }
}

/// S17: the history is kept on disk – a restart of the service keeps it, numbers go on.
#[test]
fn s17_the_history_survives_a_restart() {
    let rig = Rig::new("svc-history-disk");
    let server = rig.start();
    let person = rig.client("app.settings");
    assert!(set(&person, "appearance.theme", text("light")));
    let before = person.call(&History {}, WAIT).unwrap().entries;
    server.stop();
    let _again = rig.start();
    let person = rig.client("app.settings");
    let after = person.call(&History {}, WAIT).unwrap().entries;
    assert_eq!(after, before, "kept across the restart");
    assert!(set(&person, "appearance.theme", text("dark")));
    let entries = person.call(&History {}, WAIT).unwrap().entries;
    assert!(entries[0].id > before[0].id, "numbers are not reused");
}

/// `history.record`: the launcher reports a right and an installation; an app cannot.
#[test]
fn rights_and_installations_are_recorded_only_by_system_services() {
    use ultar_bus::messages::settings_history::{Record, Recorded, Subject};
    let rig = Rig::new("svc-history-record");
    let _server = rig.start();
    let launcher = rig.client("system.launcher");
    let grant = Record {
        what: Recorded::Permission {
            app: "camera".into(),
            permission: "network".into(),
            granted: true,
        },
        by: "system.shell".into(),
    };
    let id = launcher.call(&grant, WAIT).unwrap().id;
    let installed = Record {
        what: Recorded::App {
            app: "notes".into(),
            installed: true,
        },
        by: "app.store".into(),
    };
    launcher.call(&installed, WAIT).unwrap();
    let person = rig.client("app.settings");
    let entries = person.call(&History {}, WAIT).unwrap().entries;
    assert_eq!(entries[1].id, id);
    assert_eq!(
        entries[1].subject,
        Subject::Permission {
            app: "camera".into()
        }
    );
    assert_eq!(
        (entries[1].key.as_str(), entries[1].by.as_str()),
        ("network", "system.shell")
    );
    assert_eq!(entries[0].subject, Subject::App);
    assert_eq!(entries[0].new, SettingValue::Flag(true));
    // a right or an app is not taken back by settingsd
    let undo = person.call(&Undo { id }, WAIT).unwrap();
    assert_eq!(undo.outcome, UndoOutcome::Unknown);
    // an app may not report (bus policy)
    match rig.client("app.game").call(&grant, WAIT) {
        Err(BusError::Remote(code)) => assert_eq!(code, ErrorCode::PermissionDenied),
        other => panic!("{other:?}"),
    }
}
