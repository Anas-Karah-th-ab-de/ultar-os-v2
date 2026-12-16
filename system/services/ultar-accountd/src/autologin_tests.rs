//! Automatic sign-in: one user at most, changed only by an administrator, possible only on a
//! device whose data partition is encrypted and was unlocked at start (a stolen device then
//! opens nothing). The old device setting `users.auto_login` is taken over once, when nobody
//! is marked yet, and ignored afterwards.

use super::*;

fn auto(user: Option<&str>) -> Op {
    Op::AutoLogin(SetAutoLogin {
        user: user.map(str::to_owned),
    })
}

fn flags(acc: &Accounts) -> Vec<bool> {
    acc.view(true).users.iter().map(|u| u.auto_login).collect()
}

fn two_users(tag: &str) -> (Rig, Accounts) {
    let (rig, mut acc) = Rig::new(tag);
    acc.perform(create("anas", UserKind::Administrator), &rig.ports(), 0)
        .unwrap();
    acc.perform(create("leila", UserKind::Standard), &rig.ports(), 0)
        .unwrap();
    (rig, acc)
}

fn reopen(rig: &Rig) -> Accounts {
    Accounts::open(Config {
        dir: rig.dir.clone(),
        uids: (1000, 1003),
        system: parse_ids("[users]\nroot = 0\ndaemon = 1000\n").unwrap(),
        crypt: Some(rig.dir.join("crypt")),
        lab: None,
    })
}

#[test]
fn automatic_sign_in_needs_the_encrypted_data_partition_unlocked() {
    let (rig, mut acc) = two_users("auto-crypt");
    for state in [Some("none\n"), Some("locked\n"), None] {
        match state {
            Some(text) => std::fs::write(rig.dir.join("crypt"), text).unwrap(),
            None => std::fs::remove_file(rig.dir.join("crypt")).unwrap(),
        }
        assert!(!acc.view(true).auto_login_possible, "{state:?}");
        assert_eq!(
            reason(acc.precheck(&auto(Some("leila")))),
            Key::AutoLoginNeedsEncryption.key(),
            "{state:?}"
        );
        // Switching it off is always possible.
        assert!(acc.precheck(&auto(None)).is_ok());
    }
    std::fs::write(rig.dir.join("crypt"), "open\n").unwrap();
    assert!(acc.view(true).auto_login_possible);
    assert!(
        acc.needs_admin(&auto(Some("leila"))),
        "an administrator action"
    );
    acc.perform(auto(Some("leila")), &rig.ports(), 0).unwrap();
    acc.perform(auto(Some("anas")), &rig.ports(), 0).unwrap();
    assert_eq!(flags(&acc), vec![true, false], "one user at a time");
    acc.perform(auto(None), &rig.ports(), 0).unwrap();
    assert_eq!(flags(&acc), vec![false, false]);
}

#[test]
fn a_laboratory_kernel_allows_automatic_sign_in_on_plain_data() {
    let (rig, acc) = two_users("auto-lab");
    std::fs::write(rig.dir.join("crypt"), "none\n").unwrap();
    let with_lab = |text: &str| {
        std::fs::write(rig.dir.join("verity"), text).unwrap();
        let mut a = reopen(&rig);
        a.config.lab = Some(rig.dir.join("verity"));
        a.view(true).auto_login_possible
    };
    assert!(with_lab("aktiv ja\nbau labor\n"));
    assert!(!with_lab("aktiv ja\nbau release\n"));
    assert!(!with_lab("bau laboratory\n"));
    drop(acc);
}

#[test]
fn the_old_setting_is_taken_once_when_nobody_is_marked() {
    let (rig, mut acc) = two_users("legacy-once");
    assert!(acc.legacy_auto_login(Some("leila".into())));
    assert_eq!(flags(&acc), vec![false, true]);
    // Afterwards the setting is ignored, also after a restart.
    assert!(!acc.legacy_auto_login(Some("anas".into())));
    assert!(!acc.legacy_auto_login(None));
    assert_eq!(flags(&acc), vec![false, true]);
    let mut again = reopen(&rig);
    assert!(!again.legacy_auto_login(Some("anas".into())));
    assert_eq!(flags(&again), vec![false, true]);
}

#[test]
fn the_old_setting_never_overrides_a_marking_and_waits_for_its_user() {
    // A user is marked already: the setting changes nothing and is done.
    let (rig, mut acc) = two_users("legacy-marked");
    acc.perform(auto(Some("anas")), &rig.ports(), 0).unwrap();
    assert!(!acc.legacy_auto_login(Some("leila".into())));
    assert_eq!(flags(&acc), vec![true, false]);
    acc.perform(auto(None), &rig.ports(), 0).unwrap();
    assert!(!acc.legacy_auto_login(Some("leila".into())), "done");
    assert_eq!(flags(&acc), vec![false, false]);
    // Empty setting: nothing to take, done.
    let (_rig2, mut empty) = two_users("legacy-empty");
    assert!(!empty.legacy_auto_login(None));
    assert!(!empty.legacy_auto_login(Some("leila".into())));
    assert_eq!(flags(&empty), vec![false, false]);
    // The named user is not in the file yet (the credential store answers later): the value
    // waits and is taken when the user arrives.
    let (rig3, mut later) = Rig::new("legacy-later");
    assert!(!later.legacy_auto_login(Some("anas".into())));
    rig3.creds
        .set_password("anas", "Anas", &pw("installer"))
        .unwrap();
    later.adopt(&rig3.creds.users().unwrap());
    assert_eq!(flags(&later), vec![true]);
}
