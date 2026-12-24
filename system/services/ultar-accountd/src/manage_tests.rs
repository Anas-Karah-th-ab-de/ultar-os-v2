//! Managing the users of Settings › Users: a user only this service's file still names
//! (the credential store does not know it) cannot sign in and can only be removed; it never
//! counts as the device's administrator; every user that can sign in has a home folder.

use super::*;

/// The credential store forgets `name` (an account removed with `ultar-authd` directly, or a
/// file restored from a backup); the service sees it at its next look.
fn forget(rig: &Rig, acc: &mut Accounts, name: &str) {
    rig.creds.users.borrow_mut().remove(name);
    acc.adopt(&rig.creds.users().unwrap());
}

fn signs_in(acc: &Accounts, name: &str) -> bool {
    let view = acc.view(true);
    view.users
        .iter()
        .find(|u| u.name == name)
        .unwrap()
        .can_sign_in
}

#[test]
fn a_user_the_credential_store_forgot_cannot_sign_in_and_is_only_removed() {
    let (rig, mut acc) = Rig::new("orphan");
    acc.perform(create("anas", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    acc.perform(create("leila", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    acc.adopt(&rig.creds.users().unwrap());
    assert!(signs_in(&acc, "anas") && signs_in(&acc, "leila"));
    forget(&rig, &mut acc, "leila");
    assert!(signs_in(&acc, "anas"));
    assert!(!signs_in(&acc, "leila"), "marked: cannot sign in");
    // Every change but removing is refused before anybody is asked.
    let rename = Op::Rename(RenameUser {
        user: "leila".into(),
        display_name: "x".into(),
    });
    let kind = Op::Kind(SetKind {
        user: "leila".into(),
        kind: UserKind::Administrator,
    });
    for op in [rename, kind] {
        assert_eq!(reason(acc.precheck(&op)), Key::CannotSignIn.key());
    }
    // Removing works although the credential store has nothing to remove.
    let remove = Op::Remove(RemoveUser {
        user: "leila".into(),
        data: RemoveData::Keep,
    });
    assert!(acc.needs_admin(&remove), "an administrator action");
    acc.perform(remove, &rig.ports(), 0).unwrap();
    assert_eq!(acc.view(true).users.len(), 1);
    assert!(rig
        .homes
        .0
        .borrow()
        .contains(&"retire leila 1002".to_owned()));
    // While the credential store has not answered yet nobody is marked.
    let (_rig2, fresh) = Rig::new("orphan-unknown");
    assert!(fresh.view(false).users.iter().all(|u| u.can_sign_in));
}

/// Found at the device (G1, 24.12.2026): the user just added stood there as one that cannot
/// sign in and can only be removed, until the page was opened again – the answer to the change
/// was made from what the credential store had told before it.
#[test]
fn a_user_just_added_can_sign_in_and_be_changed_at_once() {
    let (rig, mut acc) = Rig::new("just-added");
    acc.perform(create("anas", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    acc.adopt(&rig.creds.users().unwrap());
    acc.perform(create("leila", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    assert!(signs_in(&acc, "leila"), "in the answer to the change itself");
    let rename = Op::Rename(RenameUser {
        user: "leila".into(),
        display_name: "Leila K.".into(),
    });
    acc.perform(rename, &rig.ports(), 0).unwrap();
    // removed: the name is no account any more, whoever asks next
    let remove = Op::Remove(RemoveUser {
        user: "leila".into(),
        data: RemoveData::Keep,
    });
    acc.perform(remove, &rig.ports(), 0).unwrap();
    assert!(!acc.can_sign_in("leila"));
    assert!(signs_in(&acc, "anas"));
}

#[test]
fn an_administrator_that_cannot_sign_in_does_not_keep_the_device_managed() {
    let (rig, mut acc) = Rig::new("orphan-admin");
    acc.perform(create("anas", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    acc.perform(create("ghost", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    forget(&rig, &mut acc, "ghost");
    // anas is the only administrator that can sign in: it stays one and stays.
    let down = Op::Kind(SetKind {
        user: "anas".into(),
        kind: UserKind::Standard,
    });
    assert_eq!(reason(acc.precheck(&down)), Key::LastAdmin.key());
    let remove = |user: &str| {
        Op::Remove(RemoveUser {
            user: user.into(),
            data: RemoveData::Delete,
        })
    };
    assert_eq!(reason(acc.precheck(&remove("anas"))), Key::LastAdmin.key());
    // The forgotten administrator goes, its files with it when asked.
    acc.perform(remove("ghost"), &rig.ports(), 0).unwrap();
    assert!(rig.homes.0.borrow().contains(&"delete ghost".to_owned()));
    assert!(rig.creds.users.borrow().contains_key("anas"));
}

#[test]
fn the_kind_changes_in_the_credential_store_and_the_file_together() {
    let (rig, mut acc) = Rig::new("kind");
    acc.perform(create("anas", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    acc.perform(create("leila", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    let to = |user: &str, kind| {
        Op::Kind(SetKind {
            user: user.into(),
            kind,
        })
    };
    assert!(acc.needs_admin(&to("leila", UserKind::Administrator)));
    acc.perform(to("leila", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    assert!(rig.creds.users.borrow()["leila"].2);
    // Two administrators: one may become standard, then the other is the last one.
    acc.perform(to("anas", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    assert!(!rig.creds.users.borrow()["anas"].2);
    let last = to("leila", UserKind::Standard);
    assert_eq!(reason(acc.precheck(&last)), Key::LastAdmin.key());
    let kinds: Vec<UserKind> = acc.view(true).users.iter().map(|u| u.kind).collect();
    assert_eq!(kinds, vec![UserKind::Standard, UserKind::Administrator]);
}

#[test]
fn every_user_that_can_sign_in_gets_a_missing_home_folder() {
    let (rig, mut acc) = Rig::new("homes");
    // The installer's account: only in the credential store, no home folder yet.
    rig.creds
        .set_password("anas", "أنس", &pw("installer"))
        .unwrap();
    rig.creds.update("anas", None, Some(true)).unwrap();
    acc.adopt(&rig.creds.users().unwrap());
    assert_eq!(acc.ensure_homes(&rig.homes), 1);
    assert_eq!(*rig.homes.0.borrow(), vec!["ensure anas 1001"]);
    // A user the credential store forgot gets none.
    acc.perform(create("leila", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    forget(&rig, &mut acc, "leila");
    rig.homes.0.borrow_mut().clear();
    acc.ensure_homes(&rig.homes);
    assert_eq!(*rig.homes.0.borrow(), vec!["ensure anas 1001"]);
    // Not known yet (the credential store never answered): nothing is made.
    let (rig2, mut fresh) = Rig::new("homes-unknown");
    assert_eq!(fresh.ensure_homes(&rig2.homes), 0);
    // A folder that cannot be made is worth a log record, never a stop.
    *rig.homes.1.borrow_mut() = true;
    assert_eq!(acc.ensure_homes(&rig.homes), 0);
    assert_eq!(acc.take_warnings(), vec!["home_not_made"]);
}
