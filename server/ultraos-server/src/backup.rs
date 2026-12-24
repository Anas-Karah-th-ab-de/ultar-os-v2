//! Backup and restore of what the server keeps: the database and the file store (OFFEN-PLAN 7.9).
//!
//! `ultraos-server admin backup <new-dir>` works while the service runs: SQLite writes one
//! consistent copy (`VACUUM INTO`), then every file the copy names is copied and its digest
//! checked on the way. [`MARKER`] is written last; a directory without it is no backup.
//! With the backup before it named as well (`backup <new-dir> <before>`), a file both hold is
//! linked, not copied: daily backups cost the images once, not every day, and none of them hangs
//! on the running store. `backup-check` reads a backup as a restore would – the digests, SQLite's own check, the
//! schema – and `restore` does the same and then puts it in place, only where no database is.
//!
//! None of these opens the running database through [`crate::db::Db`]: that would migrate it, and
//! a backup made just before an update must hold the state before it.
//!
//! Not in it: the settings of the service (`ULTRAOS_SECRET`, the portal's key, the helper's key
//! file). A backup holds password hashes and e-mail addresses: its files are readable by their
//! owner only, and it belongs encrypted wherever it is taken.

use crate::files::{FileError, FileStore};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The database in a backup.
pub const DATABASE: &str = "ultraos.sqlite";
/// The directory of the stored files in a backup.
pub const FILES: &str = "files";
/// Written last: what the backup holds.
pub const MARKER: &str = "backup.json";

/// What a backup holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// Time of the copy (Unix seconds).
    pub created: i64,
    /// Schema version of the database.
    pub schema: i64,
    /// Digest of the database copy.
    pub database: String,
    /// Number of accounts.
    pub accounts: i64,
    /// Number of files.
    pub files: usize,
    /// Digests the database names whose file was missing or damaged in the store.
    pub missing: Vec<String>,
}

/// Why a backup was not made, not accepted or not put back.
#[derive(Debug)]
pub enum BackupError {
    /// The directory (or, for a restore, a database) is there already.
    Exists(PathBuf),
    /// Not a complete backup, or damaged; the word says what.
    Damaged(String),
    /// Reading or writing failed.
    Io(io::Error),
    /// SQLite failed.
    Db(rusqlite::Error),
}

impl BackupError {
    /// Message key for the command line (see [`crate::msg`]).
    pub fn message_key(&self) -> &'static str {
        match self {
            BackupError::Exists(_) => "backup.error.exists",
            BackupError::Damaged(_) => "backup.error.damaged",
            BackupError::Io(_) => "backup.error.io",
            BackupError::Db(_) => "admin.error.database",
        }
    }

    /// Technical detail, not translated.
    pub fn detail(&self) -> String {
        match self {
            BackupError::Exists(path) => path.display().to_string(),
            BackupError::Damaged(what) => what.clone(),
            BackupError::Io(e) => e.to_string(),
            BackupError::Db(e) => e.to_string(),
        }
    }
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.message_key(), self.detail())
    }
}

impl std::error::Error for BackupError {}

impl From<io::Error> for BackupError {
    fn from(e: io::Error) -> Self {
        BackupError::Io(e)
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(e: rusqlite::Error) -> Self {
        BackupError::Db(e)
    }
}

impl From<FileError> for BackupError {
    fn from(e: FileError) -> Self {
        match e {
            FileError::Io(e) => BackupError::Io(e),
            FileError::InvalidName => BackupError::Damaged("file name".into()),
        }
    }
}

/// Opens an existing database without migrating it.
fn open(path: &Path) -> Result<Connection, BackupError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

/// Makes the files of a backup its owner's only.
fn private(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

fn sync(path: &Path) -> io::Result<()> {
    std::fs::File::open(path)?.sync_all()
}

fn digest(path: &Path) -> io::Result<String> {
    let mut input = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            return Ok(hex::encode(hasher.finalize()));
        }
        hasher.update(&buf[..n]);
    }
}

/// The digests of every stored file the database names (none before schema 1).
fn named_files(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let schema: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if schema < 1 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT sha256 FROM store_versions WHERE stored = 1
         UNION SELECT sha256 FROM store_apps WHERE stored = 1
         UNION SELECT sha256 FROM releases WHERE stored = 1 ORDER BY 1",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    rows.collect()
}

/// Copies the file `sha256` from one store to the other; `false`: it is not there, or its content
/// is not what its name says (then nothing under that name is left in `to`).
fn copy_file(from: &FileStore, to: &FileStore, sha256: &str) -> Result<bool, BackupError> {
    let source = from.path_for(sha256)?;
    if !source.is_file() {
        return Ok(false);
    }
    let stored = to.import(&source)?;
    if stored.sha256 == sha256 {
        return Ok(true);
    }
    std::fs::remove_file(to.path_for(&stored.sha256)?)?;
    Ok(false)
}

/// Gives the file `sha256` of the earlier backup `before` a second name in `to`. `false`: it is
/// not there or damaged, or the two are on different disks; then it has to be copied.
fn link_file(before: &FileStore, to: &FileStore, sha256: &str) -> Result<bool, BackupError> {
    let (old, new) = (before.path_for(sha256)?, to.path_for(sha256)?);
    std::fs::create_dir_all(to.dir())?;
    if std::fs::hard_link(&old, &new).is_err() {
        return Ok(false);
    }
    if digest(&new)? == sha256 {
        return Ok(true);
    }
    std::fs::remove_file(&new)?;
    Ok(false)
}

/// Writes a backup of `database` and `files` into the new directory `target`; what the backup in
/// `before` holds already is linked. A file the store lost is named in [`Summary::missing`] –
/// the accounts are worth more than a complete store.
pub fn create(
    database: &Path,
    files: &FileStore,
    target: &Path,
    before: Option<&Path>,
) -> Result<Summary, BackupError> {
    let source = open(database)?;
    match std::fs::create_dir(target) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            return Err(BackupError::Exists(target.to_owned()))
        }
        other => other?,
    }
    private(target, 0o700)?;
    let copy = target.join(DATABASE);
    source.execute("VACUUM INTO ?1", [copy.to_string_lossy()])?;
    drop(source);
    private(&copy, 0o600)?;
    sync(&copy)?;
    let conn = open(&copy)?;
    let store = FileStore::new(target.join(FILES));
    let before = before.map(|dir| FileStore::new(dir.join(FILES)));
    let (mut held, mut missing) = (0, Vec::new());
    for sha256 in named_files(&conn)? {
        let linked = match &before {
            Some(before) => link_file(before, &store, &sha256)?,
            None => false,
        };
        if linked || copy_file(files, &store, &sha256)? {
            held += 1;
        } else {
            missing.push(sha256);
        }
    }
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0));
    let summary = Summary {
        created: crate::db::now(),
        schema: one("PRAGMA user_version")?,
        accounts: one("SELECT COUNT(*) FROM accounts")?,
        database: digest(&copy)?,
        files: held,
        missing,
    };
    drop(conn);
    let text = serde_json::to_vec_pretty(&summary).map_err(io::Error::from)?;
    let mut marker = std::fs::File::create_new(target.join(MARKER))?;
    marker.write_all(&text)?;
    marker.sync_all()?;
    sync(target)?;
    Ok(summary)
}

/// Reads the backup in `dir` whole and says what it holds, or what is wrong with it.
pub fn check(dir: &Path) -> Result<Summary, BackupError> {
    let damaged = |what: &str| BackupError::Damaged(what.to_owned());
    let text = std::fs::read(dir.join(MARKER)).map_err(|_| damaged(MARKER))?;
    let summary: Summary = serde_json::from_slice(&text).map_err(|_| damaged(MARKER))?;
    let database = dir.join(DATABASE);
    if digest(&database).ok().as_deref() != Some(summary.database.as_str()) {
        return Err(damaged(DATABASE));
    }
    if summary.schema > crate::migrate::LATEST {
        return Err(damaged("newer schema"));
    }
    // immutable: the check leaves no journal in the backup and works on a read-only medium
    let conn = open_copy(dir)?;
    let verdict: String = conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))?;
    if verdict != "ok" {
        return Err(BackupError::Damaged(verdict));
    }
    let store = FileStore::new(dir.join(FILES));
    let mut held = 0;
    for sha256 in named_files(&conn)? {
        if summary.missing.contains(&sha256) {
            continue;
        }
        if digest(&store.path_for(&sha256)?).ok().as_deref() != Some(sha256.as_str()) {
            return Err(BackupError::Damaged(sha256));
        }
        held += 1;
    }
    if held != summary.files {
        return Err(damaged("file count"));
    }
    Ok(summary)
}

/// `path` in a `file:` URI: what has a meaning there is escaped.
fn uri_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.replace('%', "%25")
        .replace('?', "%3f")
        .replace('#', "%23")
}

/// Puts the backup in `dir` in place: the files into `files`, then the database at `database` in
/// one step. Refused where a database (or a journal of one) is – it is never overwritten.
pub fn restore(dir: &Path, database: &Path, files: &FileStore) -> Result<Summary, BackupError> {
    let beside = |suffix: &str| {
        let mut name = database.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    for path in [database.to_owned(), beside("-wal"), beside("-journal")] {
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(BackupError::Exists(path));
        }
    }
    let summary = check(dir)?;
    let source = FileStore::new(dir.join(FILES));
    let names = named_files(&open_copy(dir)?)?;
    for sha256 in names.iter().filter(|s| !summary.missing.contains(s)) {
        if !copy_file(&source, files, sha256)? {
            return Err(BackupError::Damaged(sha256.clone()));
        }
    }
    let part = beside(".restore");
    let _ = std::fs::remove_file(&part);
    std::fs::copy(dir.join(DATABASE), &part)?;
    private(&part, 0o600)?;
    if digest(&part)? != summary.database {
        return Err(BackupError::Damaged(DATABASE.to_owned()));
    }
    sync(&part)?;
    std::fs::rename(&part, database)?;
    if let Some(parent) = database.parent().filter(|p| !p.as_os_str().is_empty()) {
        sync(parent)?;
    }
    Ok(summary)
}

fn open_copy(dir: &Path) -> Result<Connection, BackupError> {
    let uri = format!("file:{}?immutable=1", uri_path(&dir.join(DATABASE)));
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    Ok(Connection::open_with_flags(uri, flags)?)
}
