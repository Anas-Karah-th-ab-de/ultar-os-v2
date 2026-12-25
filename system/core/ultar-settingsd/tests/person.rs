//! Values per person over the real bus (OFFEN-PLAN 1.6): the person in front
//! (`session.state`, only the session service publishes it) decides whose own values every
//! caller reads and changes; another person's values are neither read nor changed, the
//! device-wide ones stay shared, the history shows a person only their own changes.

mod common;

use common::{Rig, WAIT};
use std::time::{Duration, Instant};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{Changed, Get, PersonValues, Set, SettingValue};
use ultar_bus::messages::settings_history::History;
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_settingsd::server::Server;

fn get(client: &Client, key: &str) -> SettingValue {
    client
        .call(&Get { key: key.into() }, WAIT)
        .unwrap()
        .value
        .unwrap()
}

fn set(client: &Client, key: &str, value: &str) {
    let call = Set {
        key: key.into(),
        value: SettingValue::Text(value.into()),
    };
    assert!(client.call(&call, WAIT).unwrap().changed);
}

fn text(value: &str) -> SettingValue {
    SettingValue::Text(value.into())
}

fn in_front(sessiond: &Client, user: Option<&str>) {
    let state = SessionState {
        user: user.map(str::to_owned),
        signed_in: user.into_iter().map(str::to_owned).collect(),
    };
    sessiond.publish(&state).unwrap();
}

/// Waits for the `settings.changed` of `key` to `value` (other keys are skipped).
fn changed_to(changes: &ultar_bus::TypedSubscription<Changed>, key: &str, value: &str) {
    let until = Instant::now() + WAIT;
    while Instant::now() < until {
        let change = match changes.recv_timeout(WAIT) {
            Ok(change) => change,
            Err(error) => panic!("waiting for {key} = {value}: {error:?}"),
        };
        if change.key == key && change.value == text(value) {
            return;
        }
    }
    panic!("no change of {key} to {value}");
}

/// Waits until the person's file is on disk: the switch to the person was handled.
fn written(rig: &Rig, server: &Server, file: &str) {
    let until = Instant::now() + WAIT;
    while !rig.store_dir().join(file).exists() {
        assert!(Instant::now() < until, "{file} not written");
        rig.advance(1);
        server.tick();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn every_person_reads_and_changes_only_their_own_values() {
    let rig = Rig::new("svc-person");
    let server = rig.start();
    let sessiond = rig.client("system.sessiond");
    let app = rig.client("app.settings");
    let viewer = rig.client("app.viewer");
    let changes = viewer.subscribe::<Changed>().unwrap();

    in_front(&sessiond, Some("anna"));
    written(&rig, &server, "person-anna.toml");
    set(&app, "appearance.theme", "light");
    set(&app, "power.mode", "performance");
    changed_to(&changes, "power.mode", "performance");

    // Bert comes in front: his own theme (the default), the device's power mode
    in_front(&sessiond, Some("bert"));
    changed_to(&changes, "appearance.theme", "dark");
    assert_eq!(
        get(&app, "appearance.theme"),
        text("dark"),
        "not Anna's value"
    );
    assert_eq!(get(&app, "power.mode"), text("performance"), "shared");
    set(&app, "appearance.theme", "auto");

    // counter-check: Anna's value is still hers, Bert's change did not reach it
    in_front(&sessiond, Some("anna"));
    changed_to(&changes, "appearance.theme", "light");
    assert_eq!(get(&app, "appearance.theme"), text("light"));

    // the history shows Anna her change and the shared one, not Bert's
    let keys = |client: &Client| -> Vec<(String, SettingValue)> {
        client
            .call(&History {}, WAIT)
            .unwrap()
            .entries
            .into_iter()
            .map(|e| (e.key, e.new))
            .collect()
    };
    let seen = keys(&app);
    assert!(seen.contains(&("appearance.theme".into(), text("light"))));
    assert!(seen.contains(&("power.mode".into(), text("performance"))));
    assert!(!seen.contains(&("appearance.theme".into(), text("auto"))));

    // nobody signed in: the default file, untouched by both
    in_front(&sessiond, None);
    changed_to(&changes, "appearance.theme", "dark");
    let seen = keys(&app);
    assert!(!seen.iter().any(|(key, _)| key == "appearance.theme"));
    drop(server);

    // after a restart each file still holds its person's value
    let server = rig.start();
    in_front(&sessiond, Some("bert"));
    changed_to(&changes, "appearance.theme", "auto");
    drop(server);
}

/// Whoever acts once for the person who signed in waits for `settings.person`: every change of
/// the values has arrived before it.
#[test]
fn whose_values_are_in_effect_is_said_after_the_last_change() {
    let rig = Rig::new("svc-person-said");
    let server = rig.start();
    let sessiond = rig.client("system.sessiond");
    let app = rig.client("app.settings");
    let viewer = rig.client("app.viewer");
    let persons = viewer.subscribe::<PersonValues>().unwrap();
    let changes = viewer.subscribe::<Changed>().unwrap();
    let said = |user: Option<&str>| {
        let values = persons.recv_timeout(WAIT).unwrap();
        assert_eq!(values.user.as_deref(), user);
    };
    in_front(&sessiond, Some("anna"));
    said(Some("anna"));
    set(&app, "appearance.theme", "light");
    for (user, theme) in [("bert", "dark"), ("anna", "light")] {
        in_front(&sessiond, Some(user));
        said(Some(user));
        assert_eq!(get(&app, "appearance.theme"), text(theme), "{user}");
        changed_to(&changes, "appearance.theme", theme);
    }
    in_front(&sessiond, None);
    said(None);
    // whoever comes later still learns whose values these are
    let game = rig.client("app.viewer");
    let late = game.subscribe::<PersonValues>().unwrap();
    assert_eq!(late.recv_timeout(WAIT).unwrap().user, None);
    drop(server);
}

/// Her account is removed: her own values and what the history says about them go, his stay
/// (OFFEN-PLAN 1.6).
#[test]
fn nothing_of_a_removed_account_stays() {
    let rig = Rig::new("svc-person-removed");
    let server = rig.start();
    let sessiond = rig.client("system.sessiond");
    let accountd = rig.client("system.accountd");
    let app = rig.client("app.settings");
    let viewer = rig.client("app.viewer");
    let persons = viewer.subscribe::<PersonValues>().unwrap();
    for user in ["anna", "bert"] {
        in_front(&sessiond, Some(user));
        let said = persons.recv_timeout(WAIT).unwrap().user;
        assert_eq!(said.as_deref(), Some(user));
        set(&app, "appearance.theme", "light");
        written(&rig, &server, &format!("person-{user}.toml"));
    }
    let hers = rig.store_dir().join("person-anna.toml");
    let removed = RemovedAccounts {
        names: vec!["anna".into(), "../person-bert".into()],
    };
    accountd.publish(&removed).unwrap();
    let until = Instant::now() + WAIT;
    while hers.exists() {
        assert!(Instant::now() < until, "her values are still there");
        std::thread::sleep(Duration::from_millis(10));
    }
    rig.advance(2000);
    server.tick();
    assert!(!hers.exists() && rig.store_dir().join("person-bert.toml").exists());
    assert_eq!(get(&app, "appearance.theme"), text("light"), "his own");
    drop(server);
    let kept = ultar_settingsd::history_store::load(&rig.store_dir());
    assert!(!kept.is_empty());
    assert!(kept.persons().iter().all(|(_, person)| person == "bert"));
}

#[test]
fn only_the_session_service_says_who_is_in_front() {
    let rig = Rig::new("svc-person-forged");
    let _server = rig.start();
    let app = rig.client("app.game");
    let forged = SessionState {
        user: Some("bert".into()),
        signed_in: vec!["bert".into()],
    };
    // an app cannot pretend another person is in front
    assert!(matches!(
        app.publish(&forged),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    // counter-check: the session service may
    rig.client("system.sessiond").publish(&forged).unwrap();
}
