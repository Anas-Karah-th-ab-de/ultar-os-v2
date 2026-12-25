//! Keeping logins: a new vault, a new login in it, another password for one
//! (OFFEN-PLAN 11.8). The file stays the person's KeePass file, so nothing in it may get lost:
//!
//! * it is read again from the disk for every change (another program may have written it),
//! * it is first written and read back unchanged ([`nothing_lost`]); a file with anything
//!   this program does not know how to write is left alone ([`VaultError::Foreign`]),
//! * the old password of a login goes to the entry's history, as KeePass programs do,
//! * the result is opened again before it takes the place of the old file, which stays beside
//!   it as `<name>.kdbx.bak`,
//! * the file changes in one step (a new file, `fsync`, rename), readable by its owner only.
//!
//! A KDBX 3 file is refused ([`VaultError::Old`]); a KDBX 4.0 one becomes 4.1, which KeePassXC
//! reads since 2.7 and KeePass since 2.48. The master password stays in memory while the vault
//! is open, like the logins, and is zeroed with them.

use super::vault::{check, read, Vault, VaultError};
use keepass::config::KdfConfig;
use keepass::db::{fields, EntryId};
use keepass::{Database, DatabaseKey};
use quick_xml::events::Event;
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// Shortest master password of a new vault, in characters.
pub const MIN_MASTER: usize = 12;
/// Length of a password made here.
const MADE: usize = 20;
/// The characters of a password made here: none that looks like another (`l`, `1`, `O`, `0`).
const LETTERS: [&[u8]; 4] = [
    b"abcdefghijkmnopqrstuvwxyz",
    b"ABCDEFGHJKLMNPQRSTUVWXYZ",
    b"23456789",
    b"!#%+-_=?.:",
];

/// A login the person wants kept.
#[derive(Clone)]
pub struct NewLogin {
    /// The site's host.
    pub host: String,
    /// The user name.
    pub user: String,
    /// The password.
    pub password: Zeroizing<String>,
}

fn key(master: &str) -> DatabaseKey {
    DatabaseKey::new().with_password(master)
}

fn bytes_of(db: &Database, master: &str) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let mut out = Vec::new();
    db.save(&mut out, key(master))
        .map_err(|_| VaultError::Write)?;
    Ok(Zeroizing::new(out))
}

fn parse(data: &[u8], master: &str) -> Result<Database, VaultError> {
    Database::parse(data, key(master)).map_err(|e| match e {
        keepass::error::DatabaseOpenError::Key(_) => VaultError::Key,
        _ => VaultError::Format,
    })
}

/// How many values each kind of element has, by its path in the document. What says nothing (an
/// empty element, `null`, the all-zero id for "none") is not counted: it may be left out.
fn values(xml: &[u8]) -> Option<BTreeMap<String, usize>> {
    const NONE: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
    let says = |text: &str| {
        let text = text.trim();
        !text.is_empty() && text != NONE && !text.eq_ignore_ascii_case("null")
    };
    let mut reader = quick_xml::Reader::from_reader(xml);
    // the open elements, and whether the innermost one said something
    let (mut path, mut said) = (Vec::new(), false);
    let (mut out, mut buf) = (BTreeMap::new(), Vec::new());
    loop {
        match reader.read_event_into(&mut buf).ok()? {
            Event::Start(e) => {
                path.push(e.name().as_ref().to_owned());
                said = false;
            }
            Event::Empty(e) if e.attributes().flatten().any(|a| a.key.as_ref() == "Ref") => {
                let what = format!("{}/{}@Ref", path.join("/"), e.name().as_ref());
                *out.entry(what).or_default() += 1;
            }
            Event::Text(t) => said |= says(&t),
            // `&amp;` and the like are part of a text, however often a program writes them
            Event::GeneralRef(_) | Event::CData(_) => said = true,
            Event::End(_) => {
                if std::mem::take(&mut said) {
                    *out.entry(path.join("/")).or_default() += 1;
                }
                path.pop();
            }
            Event::Eof => return Some(out),
            _ => {}
        }
        buf.clear();
    }
}

/// `true` when `db`, read from `data`, comes back whole from being written: the same groups,
/// entries, histories, attachments and settings, and no element of the file is missing –
/// also none this program has no name for.
fn nothing_lost(data: &[u8], db: &Database, master: &str) -> bool {
    let mut probe = db.clone();
    // the key of the copy, thrown away at once, needs no slow derivation
    probe.config.kdf_config = KdfConfig::Aes { rounds: 1 };
    let Ok(written) = bytes_of(&probe, master) else {
        return false;
    };
    let whole = parse(&written, master).is_ok_and(|again| again == probe);
    let xml = |mut data: &[u8]| {
        let xml = Database::get_xml(&mut data, key(master))
            .ok()
            .map(Zeroizing::new);
        xml.and_then(|x| values(&x))
    };
    let (Some(before), Some(after)) = (xml(data), xml(&written)) else {
        return false;
    };
    let kept = |(what, n): (&String, &usize)| after.get(what).is_some_and(|m| m >= n);
    whole && before.iter().all(kept)
}

/// The entry of `login`'s site and user, outside the recycle bin.
fn entry_of(db: &Database, login: &NewLogin) -> Option<EntryId> {
    let bin = db.meta.recyclebin_uuid;
    let same = |e: &keepass::db::EntryRef<'_>| {
        let host = e.get_url().and_then(super::vault::host_of_entry);
        host.as_deref() == Some(login.host.as_str())
            && e.get_username().unwrap_or_default() == login.user
    };
    let mut entries = db
        .iter_all_entries()
        .filter(|e| !super::vault::in_bin(e, bin));
    entries.find(same).map(|e| e.id())
}

/// Puts `login` into `db`: the password of the entry with its site and user, else a new entry.
fn put(db: &mut Database, login: &NewLogin) {
    let password = login.password.as_str();
    if let Some(id) = entry_of(db, login) {
        if let Some(mut entry) = db.entry_mut(id) {
            entry.edit_tracking(|e| e.set_protected(fields::PASSWORD, password));
        }
        return;
    }
    let mut root = db.root_mut();
    root.add_entry().edit(|e| {
        e.set_unprotected(fields::TITLE, login.host.as_str());
        e.set_unprotected(fields::USERNAME, login.user.as_str());
        e.set_unprotected(fields::URL, format!("https://{}/", login.host));
        e.set_protected(fields::PASSWORD, password);
    });
}

/// Keeps `login` in the vault at `path`; gives the vault as it is then.
pub fn keep(path: &Path, master: &str, login: &NewLogin) -> Result<Vault, VaultError> {
    keep_after(path, master, login, || {})
}

/// [`keep`] with something between the new file's making and its writing (tests).
fn keep_after(
    path: &Path,
    master: &str,
    login: &NewLogin,
    meanwhile: impl FnOnce(),
) -> Result<Vault, VaultError> {
    let data = Zeroizing::new(read(path).ok_or(VaultError::Read)?);
    check(&data)?;
    // the major version of the file: 3 cannot be written
    if data.get(10..12) != Some(&[4, 0]) {
        return Err(VaultError::Old);
    }
    let mut db = parse(&data, master)?;
    db.upgrade().map_err(|_| VaultError::Old)?;
    if !nothing_lost(&data, &db, master) {
        return Err(VaultError::Foreign);
    }
    put(&mut db, login);
    let new = bytes_of(&db, master)?;
    let vault = Vault::open(&new, master)?;
    if !vault.holds(&login.host, &login.user, &login.password) {
        return Err(VaultError::Write);
    }
    meanwhile();
    // written by another program while the key was derived: nothing is overwritten
    if read(path).as_deref() != Some(data.as_slice()) {
        return Err(VaultError::Changed);
    }
    replace(&backup(path), &data)?;
    replace(path, &new)?;
    Ok(vault)
}

/// Makes an empty vault at `path`; a file that is there already is never touched.
pub fn create(path: &Path, master: &str) -> Result<Vault, VaultError> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(VaultError::Changed);
    }
    let mut db = Database::new();
    db.config.kdf_config = KdfConfig::Argon2id {
        iterations: 3,
        memory: 64 * 1024 * 1024,
        parallelism: 2,
        version: argon2::Version::Version13,
    };
    let new = bytes_of(&db, master)?;
    let vault = Vault::open(&new, master)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|_| VaultError::Write)?;
    }
    replace(path, &new)?;
    Ok(vault)
}

/// Where the state before the last change is kept.
pub fn backup(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Writes `data` as `path` in one step, for the owner only.
fn replace(path: &Path, data: &[u8]) -> Result<(), VaultError> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = folder.join(format!(".{name}.neu{}", std::process::id()));
    let written = (|| {
        let mut options = std::fs::OpenOptions::new();
        let mut file = options
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(data)?;
        file.sync_all()?;
        std::fs::rename(&temp, path)?;
        std::fs::File::open(folder)?.sync_all()
    })();
    written.map_err(|_| {
        let _ = std::fs::remove_file(&temp);
        VaultError::Write
    })
}

/// A password of [`MADE`] characters with letters of both sizes, digits and signs; `None`
/// when the system gives no random numbers.
pub fn made() -> Option<Zeroizing<String>> {
    let below = |n: usize| {
        // without the bytes that would make some characters likelier than others
        let end = 256 - 256 % n;
        let mut byte = [0u8];
        loop {
            getrandom::getrandom(&mut byte).ok()?;
            if usize::from(byte[0]) < end {
                return Some(usize::from(byte[0]) % n);
            }
        }
    };
    let all: Vec<u8> = LETTERS.concat();
    let mut out = Zeroizing::new(Vec::with_capacity(MADE));
    for kind in LETTERS {
        out.push(kind[below(kind.len())?]);
    }
    while out.len() < MADE {
        out.push(all[below(all.len())?]);
    }
    for i in (1..out.len()).rev() {
        out.swap(i, below(i + 1)?);
    }
    String::from_utf8(out.to_vec()).ok().map(Zeroizing::new)
}

#[cfg(test)]
#[path = "vault_write_tests.rs"]
mod tests;
