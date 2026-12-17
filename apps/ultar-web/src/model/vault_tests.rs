use super::*;
use keepass::config::{DatabaseConfig, KdfConfig};

const MASTER: &str = "Pr0be-Tresor!x";

/// A KeePass 2 (KDBX 4) file with logins (title, user, URL, password), one in the recycle bin.
fn kdbx(kdf: KdfConfig) -> Vec<u8> {
    let mut config = DatabaseConfig::default();
    config.kdf_config = kdf;
    let mut db = Database::with_config(config);
    let mut root = db.root_mut();
    for (title, user, url, pw) in [
        ("Bank", "anas", "https://bank.example/login", "geheim-1"),
        ("Mail", "a@example.org", "mail.example.org", "geheim-2"),
        ("Ohne Adresse", "x", "", "geheim-3"),
    ] {
        let mut e = root.add_entry();
        e.set_unprotected(keepass::db::fields::TITLE, title);
        e.set_unprotected(keepass::db::fields::USERNAME, user);
        e.set_unprotected(keepass::db::fields::URL, url);
        e.set_protected(keepass::db::fields::PASSWORD, pw);
    }
    let mut bin = root.add_group();
    bin.name = "Papierkorb".into();
    let bin_id = bin.id().uuid();
    let mut gone = bin.add_entry();
    gone.set_unprotected(keepass::db::fields::URL, "https://bank.example");
    gone.set_protected(keepass::db::fields::PASSWORD, "alt");
    db.meta.recyclebin_uuid = Some(bin_id);
    let mut out = Vec::new();
    db.save(&mut out, DatabaseKey::new().with_password(MASTER))
        .unwrap();
    out
}

fn small() -> KdfConfig {
    KdfConfig::Argon2id {
        iterations: 2,
        memory: 1024 * 1024,
        parallelism: 1,
        version: argon2::Version::Version13,
    }
}

#[test]
fn a_vault_opens_with_its_master_password_and_keeps_only_logins_outside_the_bin() {
    let data = kdbx(small());
    let v = Vault::open(&data, MASTER).unwrap();
    assert_eq!(v.len(), 2, "no address, recycle bin: left out");
    let bank = v.for_host("bank.example");
    assert_eq!(bank.len(), 1);
    let l = v.get(bank[0]).unwrap();
    assert_eq!(
        (l.title.as_str(), l.user.as_str(), l.password()),
        ("Bank", "anas", "geheim-1")
    );
    // an address without scheme counts as https
    assert_eq!(v.for_host("mail.example.org").len(), 1);
    assert!(
        !format!("{l:?}").contains("geheim"),
        "the password is never printed"
    );
}

#[test]
fn a_wrong_master_password_or_a_foreign_file_is_refused() {
    let data = kdbx(small());
    assert_eq!(Vault::open(&data, "falsch").unwrap_err(), VaultError::Key);
    assert_eq!(
        Vault::open(b"kein keepass", MASTER).unwrap_err(),
        VaultError::Format
    );
    let mut cut = data.clone();
    cut.truncate(40);
    assert!(Vault::open(&cut, MASTER).is_err());
}

#[test]
fn a_file_asking_for_too_much_memory_or_time_is_refused_before_the_key_is_derived() {
    assert_eq!(
        check(&kdbx4_with(b"M", MAX_KDF_MEMORY + 1)),
        Err(VaultError::Limits)
    );
    assert_eq!(
        check(&kdbx4_with(b"I", MAX_KDF_PASSES + 1)),
        Err(VaultError::Limits)
    );
    assert_eq!(
        check(&kdbx4_with(b"R", MAX_AES_ROUNDS + 1)),
        Err(VaultError::Limits)
    );
    assert_eq!(check(&kdbx4_with(b"M", 64 * 1024 * 1024)), Ok(()));
    assert_eq!(
        check(&kdbx3_rounds(MAX_AES_ROUNDS + 1)),
        Err(VaultError::Limits)
    );
    assert_eq!(check(&kdbx3_rounds(60_000)), Ok(()));
    assert_eq!(check(&kdbx(small())), Ok(()));
    // a KDF field that claims more bytes than the file has
    let mut cut = kdbx4_with(b"M", 1);
    cut.truncate(20);
    assert_eq!(check(&cut), Err(VaultError::Format));
}

/// The outer header of a KDBX 4 file whose KDF parameters hold `key` = `n` (a u64).
fn kdbx4_with(key: &[u8], n: u64) -> Vec<u8> {
    let mut dict = vec![0x00, 0x01, 0x05];
    dict.extend_from_slice(&(key.len() as u32).to_le_bytes());
    dict.extend_from_slice(key);
    dict.extend_from_slice(&8u32.to_le_bytes());
    dict.extend_from_slice(&n.to_le_bytes());
    dict.push(0);
    let mut out = SIG.to_vec();
    out.extend_from_slice(&[1, 0, 4, 0, 11]);
    out.extend_from_slice(&(dict.len() as u32).to_le_bytes());
    out.extend_from_slice(&dict);
    out.extend_from_slice(&[0, 0, 0, 0, 0]);
    out
}

/// The outer header of a KDBX 3 file with `n` AES-KDF rounds.
fn kdbx3_rounds(n: u64) -> Vec<u8> {
    let mut out = SIG.to_vec();
    out.extend_from_slice(&[1, 0, 3, 0, 6, 8, 0]);
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    out
}

#[test]
fn a_login_fits_its_host_and_the_hosts_below_it_never_a_sibling() {
    assert!(fits("example.com", "example.com"));
    assert!(fits("example.com", "login.example.com"));
    assert!(!fits("example.com", "evilexample.com"));
    assert!(!fits("login.example.com", "example.com"));
    assert!(!fits("example.com", "example.com.evil.net"));
    assert!(
        !fits("com", "example.com"),
        "a bare top-level name never fits"
    );
}

#[test]
fn vault_files_are_found_in_the_folders_without_links() {
    let dir = std::env::temp_dir().join(format!("ultar-web-vault-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.kdbx"), b"x").unwrap();
    std::fs::write(dir.join("a.KDBX"), b"x").unwrap();
    std::fs::write(dir.join("c.txt"), b"x").unwrap();
    std::os::unix::fs::symlink(dir.join("b.kdbx"), dir.join("link.kdbx")).unwrap();
    let found = files(&[dir.clone(), dir.join("missing")]);
    let names: Vec<_> = found
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.KDBX", "b.kdbx"]);
    assert_eq!(
        Vault::open_file(&dir.join("link.kdbx"), MASTER).unwrap_err(),
        VaultError::Read
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
