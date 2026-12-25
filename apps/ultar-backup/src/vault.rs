//! The backup on a drive: made, filled, looked through, brought back, checked.
//!
//! A backup is a folder `Ultar-Backup/<name>` on the drive in restic's open format, written by
//! `rustic_core`: files are cut into pieces, every piece is stored once, compressed and encrypted
//! with a random key; the key lies beside it, encrypted with the passphrase (scrypt). Each run adds
//! a version ([`Version`]) that holds every file as it was; the oldest go when there are too many,
//! and pieces no version needs are cleared away. A run that breaks off adds no version and leaves
//! the ones there are as they were.
//!
//! The device keeps the key ([`crate::store`]), so that a run needs no passphrase; on another
//! device the passphrase opens the backup. Each device adds its versions and lets only its own old
//! ones go: a new device does not push out the files of a lost one ([`Vault::of`]). Those go when
//! the person says so ([`Vault::forget`]).

use crate::back::{self, Trouble};
use crate::drive::{Drive, Held, Meter};
use crate::secret::Secret;
use bytesize::ByteSize;
use rustic_core::repofile::{MasterKey, SnapshotFile};
use rustic_core::{
    BackupOptions, CheckOptions, ConfigOptions, Credentials, KeyOptions, LimitOption, OpenStatus,
    ParentOptions, PathList, Progress, ProgressBars, ProgressType, PruneOptions, Repository,
    RepositoryOptions, RusticError, RusticProgress, SnapshotGroupCriterion, SnapshotOptions,
};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use zeroize::Zeroizing;

/// The folder on a drive that holds its backups.
pub const FOLDER: &str = "Ultar-Backup";
/// Shortest passphrase of a new backup, in characters.
pub const LEAST: usize = 10;
/// What stands for this device and person in the backup's unencrypted key file: no name. Also
/// whose a version is when the device has none for itself.
const NOBODY: &str = "ultar";
/// Files of the drive hold so many bytes of pieces; a drive with FAT takes them, and memory holds a
/// few at a time.
const PACK: u64 = 16 << 20;
/// Most data of old versions that is written anew in one clean-up.
const REPACK: u64 = 256 << 20;

/// Why something did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The passphrase does not open this backup.
    Passphrase,
    /// The drive is not there any more, or cannot be read or written.
    Drive,
    /// The drive is full.
    Full,
    /// The backup is damaged.
    Damaged,
    /// The person ended it.
    Stopped,
    /// A run is going on already.
    Busy,
    /// The files could not be written back.
    Files,
}

impl Fault {
    /// What it means for the person, as a text key.
    pub fn key(self) -> &'static str {
        match self {
            Fault::Passphrase => "backup.fault.passphrase",
            Fault::Drive => "backup.fault.drive",
            Fault::Full => "backup.fault.full",
            Fault::Damaged => "backup.fault.damaged",
            Fault::Stopped => "backup.fault.stopped",
            Fault::Busy => "backup.fault.busy",
            Fault::Files => "backup.fault.files",
        }
    }
}

/// One version of the files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Version {
    /// Its name in the backup.
    pub id: String,
    /// Whose it is: the device's name in the backup ([`Vault::of`]).
    pub device: String,
    /// What the person called that device then; empty: not known.
    pub called: String,
    /// When it was made (Unix seconds).
    pub time: i64,
    /// Files in it.
    pub files: u64,
    /// Bytes in it, as the files have them.
    pub bytes: u64,
    /// The folders it holds, as they were named.
    pub folders: Vec<PathBuf>,
}

/// What a run did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    /// The new version.
    pub version: Version,
    /// Files that are new or changed.
    pub changed: u64,
    /// Bytes the drive holds more now.
    pub added: u64,
    /// Files that could not be read and are missing in it.
    pub unread: u64,
}

/// A backup on a drive, open.
pub struct Vault {
    drive: Drive,
    repo: Repository<OpenStatus>,
    /// Whose versions it adds.
    device: String,
    /// What the person calls that device.
    called: String,
    held: Held,
}

/// Tells the library's progress to the [`Meter`].
#[derive(Clone, Debug)]
struct Bars(Arc<Meter>);

impl ProgressBars for Bars {
    fn progress(&self, kind: ProgressType, _prefix: &str) -> Progress {
        match kind {
            ProgressType::Bytes => {
                self.0.total.store(0, Ordering::Relaxed);
                self.0.done.store(0, Ordering::Relaxed);
                Progress::new(self.clone())
            }
            _ => Progress::hidden(),
        }
    }
}

impl RusticProgress for Bars {
    fn is_hidden(&self) -> bool {
        false
    }

    fn set_length(&self, len: u64) {
        self.0.total.store(len, Ordering::Relaxed);
    }

    fn set_title(&self, _title: &str) {}

    fn inc(&self, inc: u64) {
        self.0.done.fetch_add(inc, Ordering::Relaxed);
    }

    fn finish(&self) {}
}

fn options() -> RepositoryOptions {
    // nothing of the backup is kept elsewhere on the device
    RepositoryOptions::default().no_cache(true)
}

/// What went wrong: what the drive said first, else what the library says.
fn fault(drive: &Drive, e: &RusticError) -> Fault {
    match drive.why() {
        Some(io::ErrorKind::Interrupted) => Fault::Stopped,
        Some(io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) => Fault::Full,
        // (the drive is there, but not everything on it)
        Some(io::ErrorKind::UnexpectedEof) => Fault::Damaged,
        Some(io::ErrorKind::NotFound) if drive.there() => Fault::Damaged,
        Some(_) => Fault::Drive,
        None if e.is_incorrect_password() => Fault::Passphrase,
        None => Fault::Damaged,
    }
}

impl Version {
    fn of(snap: &SnapshotFile) -> Version {
        let summary = snap.summary.as_ref();
        Version {
            id: snap.id.to_hex().to_string(),
            device: snap.hostname.clone(),
            called: snap.label.clone(),
            time: snap.time.timestamp().as_second(),
            files: summary.map_or(0, |s| s.total_files_processed),
            bytes: summary.map_or(0, |s| s.total_bytes_processed),
            folders: snap.paths.iter().map(PathBuf::from).collect(),
        }
    }
}

/// The names of those that go of `versions` (the newest first) when `keep` stay. `new` was made
/// just now and stays; one that is dated after it was made before it all the same, with a clock
/// that ran ahead or runs behind now, and goes first.
fn going<'a>(versions: &'a [Version], keep: usize, new: &Version) -> Vec<&'a str> {
    let others = versions.iter().filter(|v| v.id != new.id);
    let (ahead, before): (Vec<_>, Vec<_>) = others.partition(|v| v.time > new.time);
    let old = before.into_iter().chain(ahead).skip(keep.max(1) - 1);
    old.map(|v| v.id.as_str()).collect()
}

/// Whose the versions of a device are that keeps the name `kept` for itself
/// ([`crate::store::Kept::device`]).
pub fn whose(kept: &str) -> &str {
    match kept {
        "" => NOBODY,
        name => name,
    }
}

/// Why the backup could not be held ([`Held`]).
fn taken(e: io::Error) -> Fault {
    match e.kind() {
        io::ErrorKind::WouldBlock => Fault::Busy,
        _ => Fault::Drive,
    }
}

/// The backups on the drive mounted at `root`.
pub fn found(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join(FOLDER)) else {
        return Vec::new();
    };
    let dirs = entries.flatten().map(|e| e.path());
    let mut dirs: Vec<PathBuf> = dirs.filter(|d| d.join("config").is_file()).collect();
    dirs.sort();
    dirs
}

impl Vault {
    fn with(drive: Drive, repo: Repository<OpenStatus>) -> Result<Vault, Fault> {
        Ok(Vault {
            held: drive.hold().map_err(taken)?,
            drive,
            repo,
            device: NOBODY.to_owned(),
            called: String::new(),
        })
    }

    /// The same for the device `name` ([`crate::store::Kept::device`]), which the person calls
    /// `called`: the versions it adds are that one's. Both stand in them, encrypted like the rest.
    pub fn of(mut self, name: &str, called: &str) -> Vault {
        (self.device, self.called) = (whose(name).to_owned(), called.to_owned());
        self
    }

    /// Makes a new backup in `dir`, which holds none yet; `passphrase` opens it anywhere.
    pub fn create(dir: &Path, passphrase: &str, meter: Arc<Meter>) -> Result<Vault, Fault> {
        let config = ConfigOptions::default()
            .set_treepack_size(ByteSize::b(PACK / 4))
            .set_datapack_size(ByteSize::b(PACK))
            .set_datapack_growfactor(0u32);
        let nobody = || NOBODY.to_owned();
        let key = KeyOptions::default().hostname(nobody()).username(nobody());
        let drive = Drive::new(dir, meter);
        let bars = Bars(drive.meter());
        let made = Repository::new_with_progress(&options(), &drive.backends(), bars)
            .and_then(|r| r.init(&Credentials::password(passphrase), &key, &config));
        match made {
            Ok(repo) => Vault::with(drive, repo),
            Err(e) => Err(fault(&drive, &e)),
        }
    }

    fn open_with(dir: &Path, by: &Credentials, meter: Arc<Meter>) -> Result<Vault, Fault> {
        let drive = Drive::new(dir, meter);
        if !drive.there() {
            return Err(Fault::Drive);
        }
        let bars = Bars(drive.meter());
        let opened = Repository::new_with_progress(&options(), &drive.backends(), bars)
            .and_then(|r| r.open(by));
        match opened {
            Ok(repo) => Vault::with(drive, repo),
            Err(e) => Err(fault(&drive, &e)),
        }
    }

    /// Opens the backup in `dir` with its passphrase.
    pub fn unlock(dir: &Path, passphrase: &str, meter: Arc<Meter>) -> Result<Vault, Fault> {
        Vault::open_with(dir, &Credentials::password(passphrase), meter)
    }

    /// Opens the backup in `dir` with the key the device keeps ([`Vault::key`]).
    pub fn open(dir: &Path, key: &str, meter: Arc<Meter>) -> Result<Vault, Fault> {
        let key: MasterKey = serde_json::from_str(key).map_err(|_| Fault::Passphrase)?;
        Vault::open_with(dir, &Credentials::Masterkey(key), meter)
    }

    /// The key, for the device to keep: with it the backup opens without the passphrase.
    pub fn key(&self) -> Secret {
        let text = serde_json::to_string(&self.repo.key()).unwrap_or_default();
        Secret::new(&Zeroizing::new(text))
    }

    fn told<T>(&self, result: Result<T, Box<RusticError>>) -> Result<T, Fault> {
        result.map_err(|e| fault(&self.drive, &e))
    }

    /// The versions `which` names, the newest first.
    fn snaps(&self, which: impl Fn(&SnapshotFile) -> bool) -> Result<Vec<SnapshotFile>, Fault> {
        let mut snaps = self.told(self.repo.get_matching_snapshots(which))?;
        snaps.sort_by(|a, b| b.time.cmp(&a.time).then(b.id.cmp(&a.id)));
        Ok(snaps)
    }

    /// The versions of every device, the newest first.
    pub fn versions(&self) -> Result<Vec<Version>, Fault> {
        Ok(self.snaps(|_| true)?.iter().map(Version::of).collect())
    }

    /// Adds a version with everything in `folders` and keeps the newest `keep` versions of this
    /// device.
    pub fn run(self, folders: &[PathBuf], keep: usize) -> Result<Done, Fault> {
        let Vault {
            drive,
            repo,
            device,
            called,
            held,
        } = self;
        let told = |e: Box<RusticError>| fault(&drive, &e);
        let source: PathList = folders.iter().collect();
        let snap = SnapshotOptions::default().host(device.clone());
        let snap = snap.label(called.clone()).to_snapshot().map_err(told)?;
        let repo = repo.to_indexed_ids().map_err(told)?;
        // it goes on from this device's last version, also when the person calls it another name
        let same = SnapshotGroupCriterion::new().hostname(true).paths(true);
        let from = ParentOptions::default().group_by(same);
        let made = repo.backup(&BackupOptions::default().parent_opts(from), &source, snap);
        let made = made.map_err(told)?;
        let summary = made.summary.as_ref();
        let done = Done {
            version: Version::of(&made),
            changed: summary.map_or(0, |s| s.files_new + s.files_changed),
            added: summary.map_or(0, |s| s.data_added_packed),
            unread: summary.map_or(0, |s| s.error_count),
        };
        let kept = Vault {
            drive: drive.clone(),
            repo: repo.drop_index(),
            device,
            called,
            held,
        };
        // the new version is there: what fails from here on waits for the next run
        let _ = kept.tidy(keep, &done.version);
        Ok(done)
    }

    /// Lets the versions of this device beyond the newest `keep` go – never `new`, the one just
    /// made – and clears away what no version needs. Pieces are first marked and leave the drive a
    /// day later: a run that breaks off loses none.
    fn tidy(&self, keep: usize, new: &Version) -> Result<(), Fault> {
        let own = self.snaps(|s| s.hostname == self.device)?;
        let own: Vec<Version> = own.iter().map(Version::of).collect();
        let ids = going(&own, keep, new);
        if ids.is_empty() {
            return Ok(());
        }
        let snaps = self.told(self.repo.get_snapshots(&ids))?;
        let ids: Vec<_> = snaps.iter().map(|s| s.id).collect();
        self.told(self.repo.delete_snapshots(&ids))?;
        self.prune(PruneOptions::default())
    }

    fn prune(&self, how: PruneOptions) -> Result<(), Fault> {
        let how = how.max_repack(LimitOption::Size(ByteSize::b(REPACK)));
        let plan = self.told(self.repo.prune_plan(&how))?;
        self.told(self.repo.prune(&how, plan))
    }

    /// Nobody else is at the backup from now on; [`Fault::Busy`] while somebody is. What a run of
    /// theirs has written so far is in no version yet, so it would be cleared away.
    pub fn alone(&self) -> Result<(), Fault> {
        self.held.alone().map_err(taken)
    }

    /// Removes the versions `ids`, which the person chose – never one of this device, whatever
    /// `ids` says. How many went; what only they needed is still there ([`Vault::clear`]).
    pub fn forget(&self, ids: &[String]) -> Result<usize, Fault> {
        self.alone()?;
        // (by their ids afterwards: while the library asks which ones, they have none yet)
        let others = self.snaps(|s| s.hostname != self.device)?;
        let chosen = |s: &&SnapshotFile| ids.iter().any(|id| *id == *s.id.to_hex());
        let gone: Vec<_> = others.iter().filter(chosen).map(|s| s.id).collect();
        self.told(self.repo.delete_snapshots(&gone))?;
        Ok(gone.len())
    }

    /// Clears away at once what no version needs any more: the drive has the room again. When it
    /// breaks off, every version is whole, and the next time clears the rest.
    pub fn clear(&self) -> Result<(), Fault> {
        self.alone()?;
        self.prune(PruneOptions::default().instant_delete(true))
    }

    /// Writes `folder` of version `id` (as [`Version::folders`] names it) into the new folder `to`.
    /// When it breaks off, nothing of it stays.
    pub fn restore(self, id: &str, folder: &Path, to: &Path) -> Result<(), Fault> {
        let Vault { drive, repo, .. } = self;
        std::fs::create_dir(to).map_err(|_| Fault::Files)?;
        let written = (|| {
            let repo = repo.to_indexed()?;
            let inside = format!("{id}:{}", folder.display());
            let from = match repo.node_from_snapshot_path(&inside, |_| true) {
                // a folder that was empty is only named, it has no place in the version's tree
                Err(e) if e.context_value("node").is_some() => return Ok(()),
                from => from?,
            };
            back::bring(&repo, &from, to, &drive.meter())
        })();
        written.map_err(|trouble| {
            let _ = std::fs::remove_dir_all(to);
            match trouble {
                Trouble::Folder(e) if e.kind() == io::ErrorKind::Interrupted => Fault::Stopped,
                Trouble::Folder(_) => Fault::Files,
                Trouble::Backup(e) => fault(&drive, &e),
            }
        })
    }

    /// Reads the whole backup and compares it with its checksums.
    pub fn check(&self) -> Result<(), Fault> {
        let opts = CheckOptions::default().read_data(true);
        let found = self.told(self.repo.check(opts))?;
        self.told(found.is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_just_made_stays_whatever_the_clock_says() {
        let version = |id: &str, time| Version {
            id: id.into(),
            time,
            ..Version::default()
        };
        let all = [version("c", 300), version("b", 200), version("a", 100)];
        assert_eq!(going(&all, 2, &all[0]), ["a"]);
        assert_eq!(going(&all, 5, &all[0]), [""; 0]);
        // the battery of the clock is empty: made just now, dated long ago
        assert_eq!(going(&all, 2, &all[2]), ["b"]);
        assert_eq!(going(&all, 0, &all[2]), ["c", "b"], "at least that one");
        // the clock ran ahead when "c" was made, and is right again
        assert_eq!(going(&all, 2, &all[1]), ["c"]);
    }
}
