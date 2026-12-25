//! The password vault of the browser: a KeePass file (`.kdbx`, read with the `keepass` crate)
//! that the person keeps in Documents or Downloads, opened with its master password. Only what a
//! login needs is kept – title, user name, the site's host and the password (zeroed when the
//! vault locks) – and only an entry whose site is the page's own host, or a domain above it, is
//! offered for a page. What the person has kept is written by [`super::vault_write`] alone.
//!
//! The file is checked before its key is derived: a file that asks for more than
//! [`MAX_KDF_MEMORY`] of memory, more Argon2 passes than [`MAX_KDF_PASSES`] or more AES rounds than
//! [`MAX_AES_ROUNDS`] is refused, so a crafted file cannot take the browser's memory or minutes of
//! its time. KeePass 1 files (`.kdb`) are refused.

use keepass::{Database, DatabaseKey};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// Largest vault file read.
pub const MAX_FILE: u64 = 32 * 1024 * 1024;
/// Most memory a vault may ask for to derive its key (KeePassXC asks 64 MiB).
pub const MAX_KDF_MEMORY: u64 = 512 * 1024 * 1024;
/// Most Argon2 passes.
pub const MAX_KDF_PASSES: u64 = 100;
/// Most Argon2 lanes.
pub const MAX_KDF_LANES: u64 = 16;
/// Most AES-KDF rounds (KeePass 2 asks 60 000 by default; 50 million take seconds).
pub const MAX_AES_ROUNDS: u64 = 50_000_000;
/// Most entries kept.
pub const MAX_ENTRIES: usize = 10_000;
/// Most vault files offered.
pub const MAX_FILES: usize = 20;

/// Why a vault could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultError {
    /// The file could not be read or is larger than [`MAX_FILE`].
    Read,
    /// Not a KeePass 2 file, or a damaged one.
    Format,
    /// The file asks for more work than the limits allow.
    Limits,
    /// The master password is wrong (or a key file is needed).
    Key,
    /// A file of the format before KDBX 4: it can be read, not written.
    Old,
    /// The file holds something that would be lost by writing it.
    Foreign,
    /// Another program wrote the file meanwhile, or a file of this name is there already.
    Changed,
    /// The file could not be written.
    Write,
}

impl VaultError {
    /// The catalog key of the message.
    pub fn key(self) -> &'static str {
        match self {
            VaultError::Read => "web.vault.err.read",
            VaultError::Format => "web.vault.err.format",
            VaultError::Limits => "web.vault.err.limits",
            VaultError::Key => "web.vault.err.key",
            VaultError::Old => "web.vault.err.old",
            VaultError::Foreign => "web.vault.err.foreign",
            VaultError::Changed => "web.vault.err.changed",
            VaultError::Write => "web.vault.err.write",
        }
    }
}

/// One login of the vault.
#[derive(Clone)]
pub struct Login {
    /// Title of the entry.
    pub title: String,
    /// User name.
    pub user: String,
    /// The site's host (lower case).
    pub host: String,
    /// The password.
    password: Zeroizing<String>,
}

impl Login {
    /// The password.
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login")
            .field("title", &self.title)
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// An open vault.
#[derive(Debug, Clone, Default)]
pub struct Vault {
    logins: Vec<Login>,
}

impl Vault {
    /// Opens the vault in `data` with `password`.
    pub fn open(data: &[u8], password: &str) -> Result<Vault, VaultError> {
        check(data)?;
        let key = DatabaseKey::new().with_password(password);
        let db = Database::parse(data, key).map_err(|e| match e {
            keepass::error::DatabaseOpenError::Key(_) => VaultError::Key,
            _ => VaultError::Format,
        })?;
        Ok(Vault {
            logins: logins(&db),
        })
    }

    /// Reads the vault file at `path` (at most [`MAX_FILE`], a regular file, no link) and opens it.
    pub fn open_file(path: &Path, password: &str) -> Result<Vault, VaultError> {
        let data = Zeroizing::new(read(path).ok_or(VaultError::Read)?);
        Vault::open(&data, password)
    }

    /// A vault of these logins (tests).
    pub fn with(logins: Vec<(&str, &str, &str, &str)>) -> Vault {
        let logins = logins
            .into_iter()
            .filter_map(|(title, user, url, password)| {
                login(title.into(), user.into(), url, password)
            })
            .collect();
        Vault { logins }
    }

    /// Number of logins.
    pub fn len(&self) -> usize {
        self.logins.len()
    }

    /// `true` without logins.
    pub fn is_empty(&self) -> bool {
        self.logins.is_empty()
    }

    /// The login `i`.
    pub fn get(&self, i: usize) -> Option<&Login> {
        self.logins.get(i)
    }

    /// `true` when the login of `user` on `host` has this password.
    pub fn holds(&self, host: &str, user: &str, password: &str) -> bool {
        let same = |l: &&Login| l.host == host && l.user == user && l.password() == password;
        self.logins.iter().any(|l| same(&l))
    }

    /// The logins for a page on `host`: an entry's host is the page's host or a domain above it
    /// (`example.com` for `login.example.com`), never a sibling or a domain below.
    pub fn for_host(&self, host: &str) -> Vec<usize> {
        let host = host.to_ascii_lowercase();
        self.logins
            .iter()
            .enumerate()
            .filter(|(_, l)| fits(&l.host, &host))
            .map(|(i, _)| i)
            .collect()
    }
}

/// `true` when a login for `entry` may be filled into a page on `page`.
pub fn fits(entry: &str, page: &str) -> bool {
    // a bare top-level name ("com") or an empty host never fits
    if !entry.contains('.') {
        return false;
    }
    page == entry
        || page
            .strip_suffix(entry)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// The `.kdbx` files directly in `folders` (no links), by name, at most [`MAX_FILES`].
pub fn files(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        let Ok(dir) = std::fs::read_dir(folder) else {
            continue;
        };
        for e in dir.flatten() {
            let kdbx = e
                .path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("kdbx"));
            if kdbx && e.file_type().is_ok_and(|t| t.is_file()) {
                found.push(e.path());
            }
        }
    }
    found.sort();
    found.truncate(MAX_FILES);
    found
}

pub(super) fn read(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 <= MAX_FILE).then_some(data)
}

fn logins(db: &Database) -> Vec<Login> {
    let bin = db.meta.recyclebin_uuid;
    db.iter_all_entries()
        .filter(|e| !in_bin(e, bin))
        .filter_map(|e| {
            let title = e.get_title().unwrap_or_default().to_owned();
            let user = e.get_username().unwrap_or_default().to_owned();
            login(title, user, e.get_url()?, e.get_password()?)
        })
        .take(MAX_ENTRIES)
        .collect()
}

pub(super) fn in_bin(entry: &keepass::db::EntryRef<'_>, bin: Option<uuid::Uuid>) -> bool {
    bin.is_some_and(|bin| within(&entry.parent(), bin))
}

/// `true` when `group` is `bin` or lies in it.
fn within(group: &keepass::db::GroupRef<'_>, bin: uuid::Uuid) -> bool {
    group.id().uuid() == bin || group.parent().is_some_and(|p| within(&p, bin))
}

/// The host an entry's address names; one without a scheme counts as https.
pub(super) fn host_of_entry(url: &str) -> Option<String> {
    let url = url.trim();
    if url.contains("://") {
        return crate::url::host_of(url);
    }
    crate::url::host_of(&format!("https://{url}"))
}

fn login(title: String, user: String, url: &str, password: &str) -> Option<Login> {
    let host = host_of_entry(url)?;
    if password.is_empty() {
        return None;
    }
    Some(Login {
        title,
        user,
        host,
        password: Zeroizing::new(password.to_owned()),
    })
}

/// KeePass 2 signature.
const SIG: [u8; 8] = [0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5];

/// Checks the outer header: a KeePass 2 file (KDBX 3 or 4) whose key derivation stays within
/// the limits.
pub fn check(data: &[u8]) -> Result<(), VaultError> {
    if data.get(..8) != Some(&SIG[..]) {
        return Err(VaultError::Format);
    }
    let wide = match u16_at(data, 10)? {
        3 => false,
        4 => true,
        _ => return Err(VaultError::Format),
    };
    let mut at = 12;
    loop {
        let id = *data.get(at).ok_or(VaultError::Format)?;
        let (len, head) = if wide {
            (u32_at(data, at + 1)? as usize, 5)
        } else {
            (u16_at(data, at + 1)? as usize, 3)
        };
        let value = data
            .get(at + head..at + head + len)
            .ok_or(VaultError::Format)?;
        match id {
            0 => return Ok(()),
            // KDBX 3: AES-KDF rounds
            6 if !wide => rounds(u64_at(value, 0)?)?,
            // KDBX 4: the KDF parameters
            11 if wide => kdf(value)?,
            _ => {}
        }
        at += head + len;
    }
}

fn rounds(n: u64) -> Result<(), VaultError> {
    if n > MAX_AES_ROUNDS {
        return Err(VaultError::Limits);
    }
    Ok(())
}

/// The KDF parameters of KDBX 4 (a "variant dictionary").
fn kdf(d: &[u8]) -> Result<(), VaultError> {
    let mut at = 2;
    loop {
        let kind = *d.get(at).ok_or(VaultError::Format)?;
        if kind == 0 {
            return Ok(());
        }
        let klen = u32_at(d, at + 1)? as usize;
        let key = d.get(at + 5..at + 5 + klen).ok_or(VaultError::Format)?;
        let vat = at + 5 + klen;
        let vlen = u32_at(d, vat)? as usize;
        let value = d.get(vat + 4..vat + 4 + vlen).ok_or(VaultError::Format)?;
        let number = || match value.len() {
            4 => u32_at(value, 0).map(u64::from),
            8 => u64_at(value, 0),
            _ => Err(VaultError::Format),
        };
        let (most, n) = match key {
            b"M" => (MAX_KDF_MEMORY, number()?),
            b"I" => (MAX_KDF_PASSES, number()?),
            b"P" => (MAX_KDF_LANES, number()?),
            b"R" => (MAX_AES_ROUNDS, number()?),
            _ => (u64::MAX, 0),
        };
        if n > most {
            return Err(VaultError::Limits);
        }
        at = vat + 4 + vlen;
    }
}

fn u16_at(d: &[u8], at: usize) -> Result<u16, VaultError> {
    let b = d.get(at..at + 2).ok_or(VaultError::Format)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, VaultError> {
    let b = d.get(at..at + 4).ok_or(VaultError::Format)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(d: &[u8], at: usize) -> Result<u64, VaultError> {
    let b = d.get(at..at + 8).ok_or(VaultError::Format)?;
    let mut a = [0; 8];
    a.copy_from_slice(b);
    Ok(u64::from_le_bytes(a))
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
