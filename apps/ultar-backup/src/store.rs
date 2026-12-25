//! What the device keeps about the backup, in the app's own data area (it changes with the person
//! in front like all app data): the backup's name and key, what is left out, and how the last run
//! went. And the lock that lets one run go on at a time – the window and the background program are
//! two processes.

use crate::others::Other;
use crate::secret::Secret;
use crate::vault::Fault;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// How the last run went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    /// When it ended (Unix seconds).
    pub time: i64,
    /// Files in the version.
    pub files: u64,
    /// Bytes the drive holds more.
    pub added: u64,
    /// Files that could not be read.
    pub unread: u64,
}

/// What is kept (`backup.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The backup's folder below `Ultar-Backup` on its drive; empty: there is none yet.
    pub name: String,
    /// Its key.
    pub key: Secret,
    /// What this device is called in it: random, it tells nothing. Several devices can use one
    /// backup; each lets only its own old versions go ([`crate::vault::Vault::of`]).
    pub device: String,
    /// What the drive was called when it was there last.
    pub drive: String,
    /// The areas the person left out.
    pub skipped: Vec<String>,
    /// The last run that made a version.
    pub last: Option<Last>,
    /// Why the run after it made none (a text key of the app).
    pub failed: Option<String>,
    /// When the person was last told that a backup is overdue.
    pub told: i64,
    /// What other devices have in the backup, as it was seen last.
    pub others: Vec<Other>,
    /// Versions were removed, but what only they needed is still there: the next run clears it
    /// away ([`crate::vault::Vault::clear`]).
    pub uncleared: bool,
}

/// The app's data area.
#[derive(Clone, Debug)]
pub struct Store(pub PathBuf);

/// One run goes on; dropping it ends that.
pub struct Turn {
    _lock: File,
}

fn private(path: &Path) -> std::io::Result<File> {
    let mut how = OpenOptions::new();
    how.write(true).create(true).truncate(false).mode(0o600);
    how.open(path)
}

impl Store {
    /// What is kept; nothing when there is nothing (or it cannot be read).
    pub fn read(&self) -> Kept {
        self.load().unwrap_or_default()
    }

    /// What is kept; nothing when there is nothing or it makes no sense.
    fn load(&self) -> std::io::Result<Kept> {
        use std::io::ErrorKind::{InvalidData, NotFound};
        let text = match std::fs::read_to_string(self.0.join("backup.json")) {
            Err(e) if matches!(e.kind(), NotFound | InvalidData) => String::new(),
            text => text?,
        };
        Ok(serde_json::from_str(&Zeroizing::new(text)).unwrap_or_default())
    }

    /// Keeps `kept`, whole or not at all.
    pub fn write(&self, kept: &Kept) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let part = self.0.join("backup.json.part");
        let _ = std::fs::remove_file(&part);
        let mut file = private(&part)?;
        file.write_all(&Zeroizing::new(serde_json::to_vec_pretty(kept)?))?;
        file.sync_all()?;
        std::fs::rename(part, self.0.join("backup.json"))
    }

    /// Changes what is kept: read anew, so that the other process's change is not lost. When it
    /// cannot be read now, nothing is written: the key would be gone.
    pub fn change(&self, f: impl FnOnce(&mut Kept)) -> std::io::Result<Kept> {
        let mut kept = self.load()?;
        f(&mut kept);
        self.write(&kept)?;
        Ok(kept)
    }

    /// Takes the turn; [`Fault::Busy`] while another run goes on. A process that ends lets go.
    pub fn turn(&self) -> Result<Turn, Fault> {
        use rustix::fs::{flock, FlockOperation};
        let _ = std::fs::create_dir_all(&self.0);
        let lock = private(&self.0.join("backup.lock")).map_err(|_| Fault::Files)?;
        flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|_| Fault::Busy)?;
        Ok(Turn { _lock: lock })
    }

    /// Whether a run goes on, here or in the other process.
    pub fn busy(&self) -> bool {
        matches!(self.turn(), Err(Fault::Busy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_run_at_a_time_and_nothing_half_is_kept() {
        let dir = std::env::temp_dir().join(format!("ultar-backup-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store(dir.join("data"));
        assert_eq!(store.read(), Kept::default(), "nothing there yet");
        let turn = store.turn().unwrap();
        assert!(store.busy());
        assert_eq!(store.turn().err(), Some(Fault::Busy));
        drop(turn);
        assert!(!store.busy());
        // only the app's own user reads the key
        store.change(|k| k.key = Secret::new("s3")).unwrap();
        store.change(|k| k.name = "a1".into()).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let file = std::fs::metadata(dir.join("data/backup.json")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
        let kept = store.read();
        assert_eq!((kept.name.as_str(), kept.key.show()), ("a1", "s3"));
        assert!(!dir.join("data/backup.json.part").exists());
        // what cannot be read (here: a link to itself) is not written over
        let place = dir.join("data/backup.json");
        std::fs::rename(&place, dir.join("data/safe")).unwrap();
        std::os::unix::fs::symlink("backup.json", &place).unwrap();
        assert!(store.change(|k| k.told = 1).is_err());
        assert!(std::fs::symlink_metadata(&place).unwrap().is_symlink());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
