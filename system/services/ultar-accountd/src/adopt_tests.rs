use super::*;
use crate::core::Config;
use crate::names::parse_ids;
use crate::store;
use std::path::PathBuf;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The accounts of `dir` (the system owns `audio` = 1001).
fn reopen(dir: &Dir, uids: (u32, u32)) -> Accounts {
    let system = parse_ids("[users]\nroot = 0\naudio = 1001\n").unwrap();
    Accounts::open(Config {
        dir: dir.0.clone(),
        uids,
        system,
        crypt: None,
        lab: None,
    })
}

fn open(tag: &str, uids: (u32, u32)) -> (Dir, Accounts) {
    let dir = std::env::temp_dir().join(format!("ultar-adopt-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = Dir(dir);
    let accounts = reopen(&dir, uids);
    (dir, accounts)
}

fn known(name: &str, display: &str, admin: bool) -> Known {
    Known {
        name: name.into(),
        display: display.into(),
        admin,
    }
}

/// The installer wrote one administrator into the credential store; this service's file
/// does not exist yet (every device installed before N11 was fixed).
#[test]
fn the_installers_account_becomes_a_listed_user_once() {
    let (dir, mut accounts) = open("installer", (1000, 1009));
    assert!(accounts.view(true).users.is_empty(), "nothing stored yet");
    let got = accounts.adopt(&[known("anas", "محمد أنس", true)]);
    assert_eq!((got.added, got.aligned, got.skipped), (1, 0, 0));
    let users = accounts.view(true).users;
    assert_eq!(users.len(), 1);
    let u = &users[0];
    assert_eq!(
        (u.name.as_str(), u.display_name.as_str()),
        ("anas", "محمد أنس")
    );
    assert_eq!((u.uid, u.kind), (1000, UserKind::Administrator));
    assert_eq!((u.picture, u.auto_login), (PictureInfo::Initials, false));
    assert!(!accounts.empty(), "the device has its administrator now");
    // Stored: a restart reads the same record, and adopting again changes nothing.
    let stored = store::load(&dir.0).unwrap();
    assert_eq!(stored.users.len(), 1);
    let mut again = reopen(&dir, (1000, 1009));
    assert_eq!(
        again.adopt(&[known("anas", "محمد أنس", true)]),
        Adopted::default()
    );
    assert_eq!(again.view(true).users[0].uid, 1000);
}

#[test]
fn ids_skip_the_system_the_taken_and_the_retired() {
    let (dir, _) = open("ids", (1000, 1009));
    let mut stored = store::Stored::default();
    stored.retired.insert(1000);
    stored.users.push(UserRecord {
        name: "leila".into(),
        uid: 1002,
        display: "Leila".into(),
        kind: UserKind::Standard,
        picture: PictureInfo::Builtin(2),
        auto_login: true,
    });
    store::save(&dir.0, &stored).unwrap();
    let mut accounts = reopen(&dir, (1000, 1009));
    let got = accounts.adopt(&[known("leila", "Leila", false), known("omar", "Omar", false)]);
    assert_eq!((got.added, got.aligned), (1, 0));
    let users = accounts.view(true).users;
    let omar = users.iter().find(|u| u.name == "omar").unwrap();
    assert_eq!(
        omar.uid, 1003,
        "1000 retired, 1001 the system's, 1002 taken"
    );
    let leila = users.iter().find(|u| u.name == "leila").unwrap();
    assert_eq!(
        (leila.picture, leila.auto_login),
        (PictureInfo::Builtin(2), true),
        "what only this file knows stays"
    );
}

#[test]
fn display_and_kind_follow_the_credential_store_and_unknown_records_stay() {
    let (dir, mut accounts) = open("align", (1000, 1009));
    accounts.adopt(&[known("anas", "Anas", true), known("sami", "Sami", false)]);
    // Later the store says otherwise (an older version kept its own copy); sami is gone there.
    let got = accounts.adopt(&[known("anas", "Anas K.", false), known("rana", "Rana", true)]);
    assert_eq!((got.added, got.aligned, got.skipped), (1, 1, 0));
    let users = accounts.view(true).users;
    let anas = users.iter().find(|u| u.name == "anas").unwrap();
    assert_eq!(
        (anas.display_name.as_str(), anas.kind),
        ("Anas K.", UserKind::Standard)
    );
    assert!(
        users.iter().any(|u| u.name == "sami"),
        "nothing is removed without an administrator"
    );
    assert_eq!(store::load(&dir.0).unwrap().users.len(), 3);
}

#[test]
fn names_of_the_system_invalid_names_and_a_full_range_are_left_out() {
    let (_dir, mut accounts) = open("skip", (1000, 1001));
    let got = accounts.adopt(&[
        known("audio", "Audio", true),
        known("Bad Name", "x", false),
        known("anas", "\u{202e}sana", true),
        known("omar", "Omar", false),
        known("rana", "Rana", false),
    ]);
    // 1001 belongs to the system: only one id is free.
    assert_eq!((got.added, got.skipped), (1, 4));
    let users = accounts.view(true).users;
    assert_eq!(users.len(), 1);
    assert_eq!(
        users[0].display_name, "anas",
        "a display name that hides its direction is not taken"
    );
    assert_eq!(accounts.take_warnings(), vec!["adopt_skipped"]);
}

#[test]
fn a_damaged_file_is_never_touched() {
    let (dir, _) = open("damaged", (1000, 1009));
    std::fs::write(
        dir.0.join(store::FILE),
        b"#ultar-accounts crc32=deadbeef\nuser x\n",
    )
    .unwrap();
    let mut accounts = reopen(&dir, (1000, 1009));
    assert_eq!(
        accounts.adopt(&[known("anas", "Anas", true)]),
        Adopted::default()
    );
    let text = std::fs::read(dir.0.join(store::FILE)).unwrap();
    assert_eq!(text, b"#ultar-accounts crc32=deadbeef\nuser x\n");
    assert!(accounts.view(true).users.is_empty());
}
