//! Finding N11: one list of local users. The installer writes the first account into the
//! credential store (`ultar-firstboot` → `/data/ultar/auth/users`), the lock screen and the
//! sign-in screen read it there. The real `ultar-accountd` must list that account in
//! `account.users` (Settings › Users) – without ever writing to the credential store.

mod common;

use common::*;
use ultar_bus::messages::account_local::{CreateUser, Secret, SetSession, UserKind};

fn create(name: &str, kind: UserKind) -> CreateUser {
    CreateUser {
        name: name.into(),
        display_name: name.into(),
        kind,
        password: Secret::new("sesame-1".into()),
        confirm: Secret::new("sesame-1".into()),
    }
}

/// A device as the installer leaves it: an administrator with a password in the credential
/// store, no file of the account service yet (also every device installed before the fix).
#[test]
fn the_installers_account_is_a_user_of_this_device() {
    let w = World::new("installer");
    w.seed("anas", "installer-pass", true);
    let before = w.cred("anas");
    let d = w.start();
    let app = connect(&w.socket, "app.settings");
    let (first, _) = w.uids();
    let list = users(&app);
    assert_eq!(list.users.len(), 1, "Settings › Users lists it: {list:?}");
    let anas = &list.users[0];
    assert_eq!(anas.name, "anas");
    assert_eq!((anas.uid, anas.kind), (first, UserKind::Administrator));
    assert!(list.credentials_available);
    assert_eq!(
        w.cred("anas"),
        before,
        "the credential store is never written"
    );
    // The sign-in screen reports the session: the account service knows the user now.
    let lock = connect(&w.socket, "system.lock");
    let after = lock
        .call(
            &SetSession {
                user: Some("anas".into()),
            },
            WAIT,
        )
        .unwrap()
        .outcome
        .unwrap();
    assert!(after.users[0].current, "the signed-in user is marked");
    // Taken in once: a restart keeps the same id.
    drop(d);
    let _d = w.start();
    assert_eq!(users(&app).users[0].uid, first);
    assert_eq!(w.cred("anas"), before);
}

/// The device has its administrator: the set-up identity no longer creates another one
/// without the system dialog (before the fix the device looked empty here).
#[test]
fn a_device_with_the_installers_account_is_not_empty() {
    let w = World::new("not-empty");
    w.seed("anas", "installer-pass", true);
    let _d = w.start();
    let installer = connect(&w.socket, "system.installer");
    let r = installer
        .call(&create("omar", UserKind::Administrator), WAIT)
        .unwrap()
        .outcome;
    let refusal = r.expect_err("needs the dialog");
    assert_eq!(refusal.reason.key, "accountd.refused.not_authorized");
    assert_eq!(w.asked(), vec!["accountd.action.create"]);
    assert!(w.cred("omar").is_none());
    // A name the credential store has is taken.
    let app = connect(&w.socket, "app.settings");
    let r = app
        .call(&create("anas", UserKind::Standard), WAIT)
        .unwrap()
        .outcome;
    assert_eq!(
        r.expect_err("taken").reason.key,
        "accountd.refused.name_taken"
    );
}

/// An account set in the credential store while the service runs (`ultar-authd passwd`)
/// shows at the next look.
#[test]
fn an_account_added_to_the_credential_store_later_shows_too() {
    let w = World::new("later");
    w.seed("anas", "installer-pass", true);
    let _d = w.start();
    let app = connect(&w.socket, "app.settings");
    assert_eq!(users(&app).users.len(), 1);
    w.seed("leila", "leila-pass", false);
    let list = users(&app);
    let leila = list
        .users
        .iter()
        .find(|u| u.name == "leila")
        .expect("leila");
    assert_eq!(leila.kind, UserKind::Standard);
}
