//! Settings › Users against the real `ultar-accountd`: administrator or standard through the
//! system dialog (never the last administrator), a user the credential store forgot is marked
//! and can be removed, and the installer's user gets its home folder from this service.

mod common;

use common::*;
use std::os::unix::fs::MetadataExt;
use ultar_accountd::store::{self, Stored, UserRecord};
use ultar_bus::messages::account_local::{
    CreateUser, PictureInfo, RemoveData, RemoveUser, RemovedAccounts, Secret, SetKind, UserKind,
};

fn seeded(tag: &str) -> World {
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
    w
}

fn kind(user: &str, kind: UserKind) -> SetKind {
    SetKind {
        user: user.into(),
        kind,
    }
}

#[test]
fn the_kind_changes_only_through_the_dialog_and_never_the_last_administrator() {
    let w = seeded("kind");
    let _d = w.start();
    let app = connect(&w.socket, "app.settings");
    // Cancelled in the dialog: nothing changes.
    w.answer(Answer::No);
    let r = app
        .call(&kind("leila", UserKind::Administrator), WAIT)
        .unwrap();
    assert_eq!(
        r.outcome.unwrap_err().reason.key,
        "accountd.refused.not_authorized"
    );
    assert!(!w.cred("leila").unwrap().admin);
    // Confirmed: the credential store and the list say administrator.
    w.answer(Answer::Yes);
    let after = app
        .call(&kind("leila", UserKind::Administrator), WAIT)
        .unwrap()
        .outcome
        .unwrap();
    assert_eq!(after.users[1].kind, UserKind::Administrator);
    assert!(w.cred("leila").unwrap().admin);
    w.answer(Answer::Yes);
    app.call(&kind("anas", UserKind::Standard), WAIT)
        .unwrap()
        .outcome
        .unwrap();
    assert_eq!(
        w.asked(),
        vec![
            "accountd.action.kind",
            "accountd.action.kind",
            "accountd.action.kind"
        ]
    );
    // leila is the last administrator now: refused before anybody is asked.
    let r = app.call(&kind("leila", UserKind::Standard), WAIT).unwrap();
    assert_eq!(
        r.outcome.unwrap_err().reason.key,
        "accountd.refused.last_admin"
    );
    assert!(w.asked().is_empty());
    assert!(w.cred("leila").unwrap().admin);
}

#[test]
fn a_user_the_credential_store_forgot_is_marked_and_removed() {
    let w = seeded("orphan");
    let _d = w.start();
    let app = connect(&w.socket, "app.settings");
    assert!(users(&app).users.iter().all(|u| u.can_sign_in));
    w.shared.lock().unwrap().creds.remove("leila");
    let list = users(&app);
    let leila = list.users.iter().find(|u| u.name == "leila").unwrap();
    assert!(!leila.can_sign_in, "{list:?}");
    assert!(list.users[0].can_sign_in);
    w.answer(Answer::Yes);
    let remove = RemoveUser {
        user: "leila".into(),
        data: RemoveData::Keep,
    };
    let left = app.call(&remove, WAIT).unwrap().outcome.unwrap();
    assert_eq!(left.users.len(), 1);
    assert_eq!(w.asked(), vec!["accountd.action.remove"]);
}

#[test]
fn the_installers_user_gets_its_home_folder() {
    let w = World::new("home");
    w.seed("anas", "installer-pass", true);
    assert!(!w.home("anas").exists());
    let d = w.start();
    let app = connect(&w.socket, "app.settings");
    let (first, _) = w.uids();
    assert_eq!(users(&app).users[0].uid, first);
    let meta = std::fs::metadata(w.home("anas")).expect("home made");
    assert!(meta.is_dir());
    assert_eq!(meta.mode() & 0o777, 0o700);
    assert_eq!(meta.uid(), first, "owned by the user");
    // An existing folder is left as it is.
    std::fs::write(w.home("anas").join("note"), b"x").unwrap();
    drop(d);
    let _d = w.start();
    assert!(w.home("anas").join("note").exists());
}

/// OFFEN-PLAN 1.6: an account goes with its files. While the launcher cannot remove them the
/// person sees why, nobody signs in with it any more and it can be removed again; then its name
/// is told to the services and never given to anybody else.
#[test]
fn a_removed_account_goes_with_its_files_and_its_name_stays_taken() {
    let w = seeded("removed");
    let d = w.start();
    let app = connect(&w.socket, "app.settings");
    let launcher = connect(&w.socket, "system.launcher");
    let removed = launcher.subscribe::<RemovedAccounts>().unwrap();
    let said = || removed.try_recv().unwrap().map(|r| r.names);
    assert_eq!(
        said(),
        None,
        "nobody was removed yet: no service wakes for it"
    );
    let remove = RemoveUser {
        user: "leila".into(),
        data: RemoveData::Keep,
    };
    w.shared.lock().unwrap().launcher_fails = true;
    w.answer(Answer::Yes);
    let refused = app.call(&remove, WAIT).unwrap().outcome.unwrap_err();
    assert_eq!(refused.reason.key, "accountd.refused.files_not_removed");
    assert!(w.cred("leila").is_none());
    let list = users(&app);
    assert!(
        !list
            .users
            .iter()
            .find(|u| u.name == "leila")
            .unwrap()
            .can_sign_in
    );
    assert_eq!(said(), None, "her things are not all gone");
    w.shared.lock().unwrap().launcher_fails = false;
    w.answer(Answer::Yes);
    let left = app.call(&remove, WAIT).unwrap().outcome.unwrap();
    assert_eq!(left.users.len(), 1);
    assert_eq!(removed.recv_timeout(WAIT).unwrap().names, ["leila"]);
    let (first, _) = w.uids();
    let asked = w.shared.lock().unwrap().removed.clone();
    let told: Vec<_> = asked.iter().map(|r| (r.uid, r.data, r.heir)).collect();
    assert_eq!(told, vec![(first + 1, RemoveData::Keep, Some(first)); 2]);
    // the name is not given again, also after a restart; whoever starts later is told
    drop(d);
    let _d = w.start();
    let late = connect(&w.socket, "system.launcher");
    let removed = late.subscribe::<RemovedAccounts>().unwrap();
    assert_eq!(removed.recv_timeout(WAIT).unwrap().names, ["leila"]);
    let again = CreateUser {
        name: "leila".into(),
        display_name: "Leila".into(),
        password: Secret::new("sesame-1".into()),
        confirm: Secret::new("sesame-1".into()),
        ..CreateUser::default()
    };
    let refused = app.call(&again, WAIT).unwrap().outcome.unwrap_err();
    assert_eq!(refused.reason.key, "accountd.refused.name_retired");
}

/// A new user stood there as "can only be removed" until the page was opened again (G1,
/// 24.12.2026): the answer to the call that creates them already says that they can sign in.
#[test]
fn a_new_user_is_told_as_one_who_can_sign_in() {
    let w = World::new("fresh");
    let _d = w.start();
    let installer = connect(&w.socket, "system.installer");
    let first = CreateUser {
        name: "anas".into(),
        display_name: "Anas".into(),
        kind: UserKind::Administrator,
        password: Secret::new("sesame-1".into()),
        confirm: Secret::new("sesame-1".into()),
    };
    let made = installer.call(&first, WAIT).unwrap().outcome.unwrap();
    assert!(made.users[0].can_sign_in, "{made:?}");
}
