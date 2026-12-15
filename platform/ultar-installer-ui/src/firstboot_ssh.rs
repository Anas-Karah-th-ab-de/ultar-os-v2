//! First start, part 3: the public SSH key typed in the installer (answer `ssh_key`) becomes an
//! allowed key of the developer access – `<dir>/authorized_keys` (`/data/ultar/entwickler`, read
//! by `ultar-sshd`). The record is hostile input: the line is checked again
//! ([`crate::ssh_key::valid`]); the directory is made 0700, the file 0600, both go to the folder's
//! one owner ([`OWNER`], the switch's user 850 – the kernel and `ultar-sshd` count the folder only
//! then, SECURITY-AUDIT S-03), a key that is there already is not added twice, and a link at the
//! directory's or the file's place is never followed.
//!
//! A key is not a switch: the access stays off. Only the remote installation's spec with `ssh = on`
//! (answer `ssh` `on`, the person asked for remote access in the spec itself) and the server edition (answer `edition`
//! `server`, no settings app with the confirmed switch) is switched on (`<dir>/an`), and only when
//! the person typed a valid key – the one deliberate act that asks for remote access. The kernel
//! starts the access at the next start (it looks at the switch before the first start runs).

use crate::engine::answers::Answers;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Name of the key file in the developer directory (as `ultar-sshd` reads it).
pub const FILE: &str = "authorized_keys";
/// Name of the switch file (`ultar-sshd`, kernel `fs::developer`).
pub const ON: &str = "an";
/// The folder's one owner: the developer access's switch (`sshd` in `rootfs/etc/ultar/ids.toml`).
pub const OWNER: u32 = 850;

/// What happened to the answer `ssh_key`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SshKey {
    /// No key was typed.
    #[default]
    None,
    /// The key was added.
    Added,
    /// The key was there already.
    Present,
    /// The value is not a valid key line (nothing written).
    Refused,
    /// Writing failed (nothing or not everything written).
    Failed,
}

/// Adds the answer's key to `dir/authorized_keys` (entries for `owner`, when given). Never fails
/// the first start.
pub fn apply_ssh_key(a: &Answers, dir: &Path, owner: Option<u32>) -> SshKey {
    let Some(line) = a.get("ssh_key").map(str::trim).filter(|l| !l.is_empty()) else {
        return SshKey::None;
    };
    if !crate::ssh_key::valid(line) {
        return SshKey::Refused;
    }
    match add(dir, line, owner) {
        Ok(true) => SshKey::Added,
        Ok(false) => SshKey::Present,
        Err(_) => SshKey::Failed,
    }
}

/// Switches the access on when the person asked for it (see the module): the server edition and a
/// key that is now allowed. Whether `dir/an` was written.
pub fn apply_switch(a: &Answers, key: SshKey, dir: &Path, owner: Option<u32>) -> bool {
    let asked = matches!(key, SshKey::Added | SshKey::Present)
        && (a.get("edition") == Some("server") || a.get("ssh") == Some("on"));
    asked && switch_on(dir, owner).is_ok()
}

/// Writes the switch `dir/an` (0600, never through a link).
fn switch_on(dir: &Path, owner: Option<u32>) -> std::io::Result<()> {
    folder(dir, owner)?;
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(o_nofollow())
        .mode(0o600)
        .open(dir.join(ON))?;
    hand_over(&f, owner)?;
    f.sync_all()
}

/// The developer directory: created when missing, a real directory (no link), 0700, `owner`'s.
fn folder(dir: &Path, owner: Option<u32>) -> std::io::Result<()> {
    fs::create_dir_all(dir.parent().unwrap_or(Path::new("/")))?;
    match fs::create_dir(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    if !fs::symlink_metadata(dir)?.file_type().is_dir() {
        return Err(std::io::Error::other(
            "developer directory is not a directory",
        ));
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    if let Some(o) = owner {
        std::os::unix::fs::lchown(dir, Some(o), Some(o))?;
    }
    Ok(())
}

/// An opened file goes to `owner` (the descriptor: no name to swap).
fn hand_over(f: &fs::File, owner: Option<u32>) -> std::io::Result<()> {
    match owner {
        Some(o) => std::os::unix::fs::fchown(f, Some(o), Some(o)),
        None => Ok(()),
    }
}

/// Type and key data of a key line (the comment does not make another key).
fn key(line: &str) -> Vec<&str> {
    line.split(' ').filter(|p| !p.is_empty()).take(2).collect()
}

fn add(dir: &Path, line: &str, owner: Option<u32>) -> std::io::Result<bool> {
    folder(dir, owner)?;
    let path = dir.join(FILE);
    let have = match fs::symlink_metadata(&path) {
        Ok(m) if !m.file_type().is_file() => {
            return Err(std::io::Error::other("authorized_keys is not a plain file"))
        }
        Ok(_) => fs::read_to_string(&path)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if have.lines().any(|l| key(l) == key(line)) {
        return Ok(false);
    }
    let mut f = OpenOptions::new()
        .append(true)
        .create(true)
        .custom_flags(o_nofollow())
        .mode(0o600)
        .open(&path)?;
    let sep = if have.is_empty() || have.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    f.write_all(format!("{sep}{line}\n").as_bytes())?;
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    hand_over(&f, owner)?;
    f.sync_all()?;
    Ok(true)
}

/// `O_NOFOLLOW` (the generic Linux value on x86_64; aarch64 has its own).
const fn o_nofollow() -> i32 {
    if cfg!(target_arch = "aarch64") {
        0o100_000
    } else {
        0o400_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ED: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl anas@pc";

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-fb-ssh-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn answers(key: Option<&str>) -> Answers {
        let mut a = Answers::default();
        if let Some(k) = key {
            a.set("ssh_key", k);
        }
        a
    }

    #[test]
    fn key_is_added_once_with_tight_modes() {
        let d = tmp("add").join("entwickler");
        assert_eq!(apply_ssh_key(&answers(Some(ED)), &d, None), SshKey::Added);
        assert_eq!(
            apply_ssh_key(&answers(Some(&format!(" {ED} "))), &d, None),
            SshKey::Present
        );
        let text = fs::read_to_string(d.join(FILE)).unwrap();
        assert_eq!(text, format!("{ED}\n"));
        assert_eq!(
            fs::metadata(&d).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(d.join(FILE)).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(d.parent().unwrap());
    }

    #[test]
    fn existing_keys_stay_and_the_new_one_follows() {
        let d = tmp("keep");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(FILE), "ssh-ed25519 AAAAother pc2").unwrap();
        assert_eq!(apply_ssh_key(&answers(Some(ED)), &d, None), SshKey::Added);
        let text = fs::read_to_string(d.join(FILE)).unwrap();
        assert_eq!(text, format!("ssh-ed25519 AAAAother pc2\n{ED}\n"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn no_key_bad_key_and_a_link_write_nothing() {
        let d = tmp("bad");
        assert_eq!(apply_ssh_key(&answers(None), &d, None), SshKey::None);
        assert_eq!(
            apply_ssh_key(&answers(Some("ssh-rsa AAAA x")), &d, None),
            SshKey::Refused
        );
        assert!(!d.join(FILE).exists());
        fs::create_dir_all(&d).unwrap();
        let target = d.join("elsewhere");
        std::os::unix::fs::symlink(&target, d.join(FILE)).unwrap();
        assert_eq!(apply_ssh_key(&answers(Some(ED)), &d, None), SshKey::Failed);
        assert!(!target.exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_key_switches_on_only_the_server_edition() {
        for (edition, key, on) in [
            (Some("server"), Some(ED), true),
            (Some("desktop"), Some(ED), false),
            (None, Some(ED), false),
            (Some("server"), None, false),
            (Some("server"), Some("ssh-rsa AAAA x"), false),
        ] {
            let d = tmp("switch");
            let mut a = answers(key);
            if let Some(e) = edition {
                a.set("edition", e);
            }
            let k = apply_ssh_key(&a, &d, None);
            assert_eq!(apply_switch(&a, k, &d, None), on, "{edition:?} {key:?}");
            assert_eq!(d.join(ON).exists(), on, "{edition:?} {key:?}");
            if on {
                let mode = fs::metadata(d.join(ON)).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn the_remote_installation_switches_on_with_a_valid_key_only() {
        for (key, ssh, on) in [
            (Some(ED), Some("on"), true),
            (Some(ED), Some("off"), false),
            (Some(ED), None, false),
            (None, Some("on"), false),
            (Some("ssh-rsa AAAA x"), Some("on"), false),
        ] {
            let d = tmp("remote");
            let mut a = answers(key);
            a.set("edition", "desktop");
            if let Some(v) = ssh {
                a.set("ssh", v);
            }
            let k = apply_ssh_key(&a, &d, None);
            assert_eq!(apply_switch(&a, k, &d, None), on, "{key:?} {ssh:?}");
            assert_eq!(d.join(ON).exists(), on);
            let _ = fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn the_folder_and_its_files_go_to_the_owner() {
        use std::os::unix::fs::MetadataExt;
        // handing over needs root (as on the device); elsewhere the owner stays the caller
        let owner = (own_uid() == 0).then_some(4242);
        let d = tmp("owner");
        let mut a = answers(Some(ED));
        a.set("edition", "server");
        let k = apply_ssh_key(&a, &d, owner);
        assert_eq!(k, SshKey::Added);
        assert!(apply_switch(&a, k, &d, owner));
        let want = owner.unwrap_or_else(own_uid);
        for p in [d.clone(), d.join(FILE), d.join(ON)] {
            assert_eq!(fs::symlink_metadata(&p).unwrap().uid(), want, "{p:?}");
        }
        // a link at the directory's place is not followed
        let _ = fs::remove_dir_all(&d);
        let target = tmp("owner-target");
        fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, &d).unwrap();
        assert_eq!(apply_ssh_key(&a, &d, owner), SshKey::Failed);
        assert!(!target.join(FILE).exists());
        let _ = fs::remove_file(&d);
        let _ = fs::remove_dir_all(&target);
    }

    /// The effective user, read from the process's own files.
    fn own_uid() -> u32 {
        use std::os::unix::fs::MetadataExt;
        let p = std::env::temp_dir().join(format!("ultar-fb-euid-{}", std::process::id()));
        fs::write(&p, b"").unwrap();
        let uid = fs::metadata(&p).unwrap().uid();
        let _ = fs::remove_file(&p);
        uid
    }
}
