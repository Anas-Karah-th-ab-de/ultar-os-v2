use super::*;
use keepass::db::Value;

const MASTER: &str = "Pr0be-Tresor!x";

fn login(host: &str, user: &str, password: &str) -> NewLogin {
    NewLogin {
        host: host.into(),
        user: user.into(),
        password: Zeroizing::new(password.into()),
    }
}

/// A vault as KeePass programs keep them: a group, a login with notes, a field of its own, tags,
/// an attachment, an older version and custom data, and one in the recycle bin.
fn rich() -> Database {
    let mut db = Database::new();
    db.config.kdf_config = KdfConfig::Aes { rounds: 10 };
    let mut root = db.root_mut();
    let mut group = root.add_group();
    group.name = "Geld".into();
    group.add_entry().edit(|e| {
        e.set_unprotected(fields::TITLE, "Bank <&> „Stadt“");
        e.set_unprotected(fields::USERNAME, "anas");
        e.set_unprotected(fields::URL, "https://bank.example/login");
        e.set_unprotected(fields::NOTES, "Zeile 1\nسطر 2");
        e.set_protected(fields::PASSWORD, "alt-1");
        e.set_protected("PIN", "4711");
        e.tags = vec!["wichtig".into(), "haus".into()];
        e.add_attachment("vertrag.txt", Value::unprotected(b"Text".to_vec()));
    });
    let id = db.iter_all_entries().next().unwrap().id();
    let mut entry = db.entry_mut(id).unwrap();
    entry.edit_tracking(|e| e.set_protected(fields::PASSWORD, "geheim-1"));
    let mut root = db.root_mut();
    let mut bin = root.add_group();
    bin.name = "Papierkorb".into();
    let bin_id = bin.id().uuid();
    bin.add_entry().edit(|e| {
        e.set_unprotected(fields::USERNAME, "leila");
        e.set_unprotected(fields::URL, "https://shop.example/");
        e.set_protected(fields::PASSWORD, "weg");
    });
    db.meta.recyclebin_uuid = Some(bin_id);
    db
}

/// A folder of its own with `rich` in it as `Tresor.kdbx`.
fn vault(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("ultar-web-keep-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Tresor.kdbx");
    std::fs::write(&path, bytes_of(&rich(), MASTER).unwrap().as_slice()).unwrap();
    (dir, path)
}

fn open(path: &Path) -> Database {
    parse(&read(path).unwrap(), MASTER).unwrap()
}

#[test]
fn a_new_login_is_kept_and_everything_else_stays_as_it_was() {
    let (dir, path) = vault("add");
    let before = open(&path);
    let old_bytes = read(&path).unwrap();
    let v = keep(&path, MASTER, &login("shop.example", "leila", "neu-9")).unwrap();
    assert!(
        v.holds("shop.example", "leila", "neu-9"),
        "the open vault knows it"
    );
    let after = open(&path);
    // the one in the recycle bin is no login: a new entry was made beside it
    let count = |db: &Database| db.iter_all_entries().count();
    assert_eq!(count(&after), count(&before) + 1);
    for e in before.iter_all_entries() {
        let same = after.entry(e.id()).expect("still there");
        assert_eq!(*same, *e, "an entry changed");
    }
    assert_eq!(after.meta.recyclebin_uuid, before.meta.recyclebin_uuid);
    // the state before is beside it, and both are the owner's alone
    assert_eq!(read(&backup(&path)).unwrap(), old_bytes);
    for p in [&path, &backup(&path)] {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let names = std::fs::read_dir(&dir).unwrap().flatten().count();
    assert_eq!(names, 2, "no temporary file is left");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_password_goes_into_the_same_entry_and_the_old_one_into_its_history() {
    let (dir, path) = vault("change");
    keep(&path, MASTER, &login("bank.example", "anas", "geheim-2")).unwrap();
    let db = open(&path);
    let bank = db
        .iter_all_entries()
        .find(|e| e.get_username() == Some("anas"));
    let bank = bank.unwrap();
    assert_eq!(bank.get_password(), Some("geheim-2"));
    assert_eq!(bank.get("PIN"), Some("4711"));
    assert_eq!(bank.attachments().count(), 1);
    let old: Vec<_> = (0..2).map(|i| bank.historical(i).unwrap()).collect();
    let old: Vec<_> = old.iter().map(|e| e.get_password().unwrap()).collect();
    assert_eq!(old, ["geheim-1", "alt-1"], "newest first");
    // another user of the same site is another login
    keep(&path, MASTER, &login("bank.example", "leila", "x-1")).unwrap();
    let v = Vault::open_file(&path, MASTER).unwrap();
    assert_eq!(v.for_host("bank.example").len(), 2);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_file_that_would_lose_something_is_left_alone() {
    let db = rich();
    let data = bytes_of(&db, MASTER).unwrap();
    assert!(nothing_lost(&data, &db, MASTER));
    // the file has more than was read from it: as if an element had no name here
    let mut poorer = db.clone();
    let bank = db
        .iter_all_entries()
        .find(|e| e.get_username() == Some("anas"));
    let id = bank.unwrap().id();
    assert!(poorer.entry_mut(id).unwrap().fields.remove("PIN").is_some());
    assert!(!nothing_lost(&data, &poorer, MASTER));
    let mut poorer = db.clone();
    poorer.entry_mut(id).unwrap().tags.clear();
    assert!(!nothing_lost(&data, &poorer, MASTER));
    // counted: what holds something, not what is empty or says "none"
    let xml = b"<K><A>1</A><A> </A><B>null</B><C/><D><E Ref=\"0\"/></D>\
<F>AAAAAAAAAAAAAAAAAAAAAA==</F><A>a &amp; b &lt; c</A></K>";
    let counted = values(xml).unwrap();
    let counted: Vec<_> = counted.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(counted, [("K/A", 2), ("K/D/E@Ref", 1)]);
}

#[test]
fn what_cannot_be_written_is_refused_and_the_file_stays() {
    let (dir, path) = vault("refused");
    let bytes = read(&path).unwrap();
    let new = login("shop.example", "leila", "neu-9");
    assert_eq!(keep(&path, "falsch", &new).unwrap_err(), VaultError::Key);
    // another program saves the vault while the new file is made
    let other = b"anders".to_vec();
    let meanwhile = || std::fs::write(&path, &other).unwrap();
    let got = keep_after(&path, MASTER, &new, meanwhile);
    assert_eq!(got.unwrap_err(), VaultError::Changed);
    assert_eq!(read(&path).unwrap(), other);
    assert!(!backup(&path).exists());
    // the format before KDBX 4: said before its key is derived
    let mut old = vec![0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5, 1, 0, 3, 0];
    old.extend_from_slice(&[0, 0, 0]);
    std::fs::write(&path, &old).unwrap();
    assert_eq!(keep(&path, MASTER, &new).unwrap_err(), VaultError::Old);
    std::fs::write(&path, &bytes).unwrap();
    assert!(keep(&path, MASTER, &new).is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_vault_never_takes_the_place_of_a_file() {
    let (dir, path) = vault("create");
    assert_eq!(create(&path, MASTER).unwrap_err(), VaultError::Changed);
    let fresh = dir.join("neu").join("Kennwörter.kdbx");
    assert!(create(&fresh, MASTER).unwrap().is_empty());
    assert!(
        check(&read(&fresh).unwrap()).is_ok(),
        "within the limits of opening"
    );
    keep(&fresh, MASTER, &login("a.example", "a", "b")).unwrap();
    assert_eq!(Vault::open_file(&fresh, MASTER).unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_made_password_has_every_kind_of_character_and_is_never_the_same() {
    let (a, b) = (made().unwrap(), made().unwrap());
    assert_ne!(*a, *b);
    for p in [a, b] {
        assert_eq!(p.len(), MADE);
        for kind in LETTERS {
            assert!(p.bytes().any(|c| kind.contains(&c)), "{:?}", p.as_str());
        }
    }
}
