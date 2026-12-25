//! Backup and restore (OFFEN-PLAN 7.9) with the real program, beside a running server: what comes
//! back is the state of the moment of the backup – accounts, signed-in devices and stored files –,
//! a damaged or unfinished backup is refused, and nothing that exists is ever overwritten.

mod common;
use common::TestServer;
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output};

/// `ultraos-server admin <words>` for the database and store in `dir`.
fn admin(dir: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ultraos-server"))
        .arg("admin")
        .args(words)
        .env("ULTRAOS_DB", dir.join("server.sqlite"))
        .env("ULTRAOS_FILES", dir.join("files"))
        .env("ULTRAOS_LOG", "off")
        .env("LANG", "en")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .output()
        .unwrap()
}

fn said(output: &Output) -> (i32, String) {
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap(), text.trim().to_owned())
}

/// A running server with an account and a stored package, and a backup of it.
fn backed_up() -> (TestServer, tempfile::TempDir, String, String) {
    let s = TestServer::start();
    let token = s.register("anna");
    let meta = json!({"id": "a.free", "name": "Free", "version": "1.0"});
    let sha256 = s.publish_app(meta, b"the package");
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("b1");
    let (code, text) = said(&admin(s.dir.path(), &["backup", target.to_str().unwrap()]));
    assert_eq!((code, text.as_str()), (0, "Backup made: 1 accounts, 1 files."));
    (s, out, token, sha256)
}

#[test]
fn what_was_backed_up_beside_the_running_server_comes_back() {
    let (s, out, token, _) = backed_up();
    let backup = out.path().join("b1");
    // after the backup: not in it
    s.register("later");
    let new = tempfile::tempdir().unwrap();
    let words = ["restore", backup.to_str().unwrap()];
    let (code, text) = said(&admin(new.path(), &words));
    assert_eq!((code, text.as_str()), (0, "Backup restored: 1 accounts, 1 files."));
    let db = new.path().join("server.sqlite");
    let restored = TestServer::start_in(new, &db, |_| {});
    // the session of then holds, the package is served, the later account is not known
    assert_eq!(restored.get_as("/v1/account/entitlements", &token).status, 200);
    let package = restored.get("/v1/store/apps/a.free/download");
    assert_eq!((package.status, package.body.as_slice()), (200, &b"the package"[..]));
    let login = json!({"username": "later", "password": "password-123"});
    assert_eq!(restored.post("/v1/account/login", None, &login).status, 401);
    // and the server that ran meanwhile was not touched
    assert_eq!(s.post("/v1/account/login", None, &login).status, 200);
}

#[test]
fn nothing_that_exists_is_overwritten() {
    let (s, out, _, _) = backed_up();
    let backup = out.path().join("b1");
    let words = ["backup", backup.to_str().unwrap()];
    let (code, text) = said(&admin(s.dir.path(), &words));
    assert!(code == 1 && text.starts_with("Already there"), "{text}");
    let words = ["restore", backup.to_str().unwrap()];
    let (code, text) = said(&admin(s.dir.path(), &words));
    assert!(code == 1 && text.starts_with("Already there"), "{text}");
    // no database there: a backup makes none
    let empty = tempfile::tempdir().unwrap();
    let target = out.path().join("b2");
    let words = ["backup", target.to_str().unwrap()];
    assert_eq!(said(&admin(empty.path(), &words)).0, 1);
    assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
    assert!(!target.exists());
}

#[test]
fn a_damaged_or_unfinished_backup_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let (_s, out, _, sha256) = backed_up();
    let backup = out.path().join("b1");
    let words = ["backup-check", backup.to_str().unwrap()];
    let check = || said(&admin(out.path(), &words));
    assert_eq!(check(), (0, "The backup is whole: 1 accounts, 1 files.".into()));
    // accounts are in it: for its owner only
    for (name, mode) in [("", 0o700), ("ultraos.sqlite", 0o600)] {
        let meta = std::fs::metadata(backup.join(name)).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, mode, "{name}");
    }
    // each part damaged, one after the other, then as it was
    for name in ["ultraos.sqlite".to_owned(), format!("files/{sha256}")] {
        let path = backup.join(&name);
        let whole = std::fs::read(&path).unwrap();
        let mut bytes = whole.clone();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        let (code, text) = check();
        assert!(code == 1 && text.contains("incomplete or damaged"), "{name}: {text}");
        let new = tempfile::tempdir().unwrap();
        let restore = ["restore", backup.to_str().unwrap()];
        assert_eq!(said(&admin(new.path(), &restore)).0, 1);
        assert_eq!(std::fs::read_dir(new.path()).unwrap().count(), 0, "{name}");
        std::fs::write(&path, &whole).unwrap();
        assert_eq!(check().0, 0);
    }
    // the marker comes last: without it the copy did not finish
    std::fs::remove_file(backup.join("backup.json")).unwrap();
    assert_eq!(check().0, 1);
}

#[test]
fn a_file_the_store_lost_is_named_and_the_rest_is_kept() {
    let s = TestServer::start();
    s.register("anna");
    let meta = |id: &str| json!({"id": id, "name": id, "version": "1.0"});
    let lost = s.publish_app(meta("a.lost"), b"lost");
    s.publish_app(meta("a.kept"), b"kept");
    std::fs::write(s.dir.path().join("files").join(&lost), b"other bytes").unwrap();
    let out = tempfile::tempdir().unwrap();
    let target = out.path().join("b");
    let (code, text) = said(&admin(s.dir.path(), &["backup", target.to_str().unwrap()]));
    assert!(code == 1 && text.contains(&lost), "{text}");
    // it is a backup all the same: the account and the other file come back
    let new = tempfile::tempdir().unwrap();
    let (code, text) = said(&admin(new.path(), &["restore", target.to_str().unwrap()]));
    assert_eq!((code, text.as_str()), (0, "Backup restored: 1 accounts, 1 files."));
}
