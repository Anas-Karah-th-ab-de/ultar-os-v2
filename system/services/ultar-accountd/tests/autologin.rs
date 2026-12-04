//! Automatic sign-in against the real `ultar-accountd`: the old device setting is taken over
//! once at start, later changes of it are ignored; the per-user switch needs the system
//! dialog and the encrypted, unlocked data partition; at most one user is marked.

mod common;

use common::*;
use std::time::{Duration, Instant};
use ultar_accountd::store::{self, Stored, UserRecord};
use ultar_bus::messages::account_local::{PictureInfo, SetAutoLogin, UserKind};

fn seeded(tag: &str, setting: Option<&str>) -> World {
    let w = World::new(tag);
    let (first, _) = w.uids();
    let record = |name: &str, uid, kind| UserRecord {
        name: name.into(),
        uid,
        display: name.into(),
        kind,
        picture: PictureInfo::Initials,
        auto_login: false,
    };
    let stored = Stored {
        users: vec![
            record("anas", first, UserKind::Administrator),
            record("leila", first + 1, UserKind::Standard),
        ],
        ..Stored::default()
    };
    store::save(&w.dir.join("state"), &stored).unwrap();
    w.seed("anas", "anas-pass", true);
    w.seed("leila", "leila-pass", false);
    w.shared.lock().unwrap().auto_login = setting.map(str::to_owned);
    w
}

fn marked(app: &ultar_bus::Client) -> Vec<String> {
    let list = users(app);
    list.users
        .into_iter()
        .filter(|u| u.auto_login)
        .map(|u| u.name)
        .collect()
}

fn wait_for(app: &ultar_bus::Client, want: &[&str]) {
    let start = Instant::now();
    while marked(app) != want {
        assert!(start.elapsed() < WAIT, "marked: {:?}", marked(app));
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn auto(user: Option<&str>) -> SetAutoLogin {
    SetAutoLogin {
        user: user.map(str::to_owned),
    }
}

#[test]
fn the_old_setting_is_taken_once_and_then_ignored() {
    let w = seeded("legacy", Some("leila"));
    let d = w.start();
    let app = connect(&w.socket, "app.settings");
    wait_for(&app, &["leila"]);
    assert!(users(&app).auto_login_possible);
    // A later change of the old setting does nothing.
    w.tell_auto_login("anas");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(marked(&app), ["leila"]);
    // The switch: through the system dialog, one user at a time.
    w.answer(Answer::Yes);
    let after = app
        .call(&auto(Some("anas")), WAIT)
        .unwrap()
        .outcome
        .unwrap();
    let names: Vec<_> = after.users.iter().filter(|u| u.auto_login).collect();
    assert_eq!(names.len(), 1);
    assert_eq!(names[0].name, "anas");
    w.answer(Answer::Yes);
    app.call(&auto(None), WAIT).unwrap().outcome.unwrap();
    assert_eq!(
        w.asked(),
        vec!["accountd.action.auto_login", "accountd.action.auto_login"]
    );
    // After a restart the old setting (still "anas") is not taken again.
    drop(d);
    let _d = w.start();
    std::thread::sleep(Duration::from_millis(700));
    assert!(marked(&app).is_empty());
}

#[test]
fn without_an_encrypted_data_partition_nobody_signs_in_by_itself() {
    let w = seeded("no-crypt", None);
    std::fs::write(w.dir.join("crypt"), "none\n").unwrap();
    let _d = w.start();
    let app = connect(&w.socket, "app.settings");
    assert!(!users(&app).auto_login_possible);
    let r = app.call(&auto(Some("leila")), WAIT).unwrap().outcome;
    assert_eq!(
        r.unwrap_err().reason.key,
        "accountd.refused.auto_login_needs_encryption"
    );
    assert!(w.asked().is_empty(), "refused before the dialog");
    assert!(marked(&app).is_empty());
}
