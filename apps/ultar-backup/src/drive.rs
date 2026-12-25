//! A folder on a drive as the place the backup lies in (what `rustic_core` calls a backend). The
//! layout is restic's: `config`, `keys/`, `snapshots/`, `index/`, `data/<2 hex>/`.
//!
//! Every file is written under a temporary name, synced and then given its name: a drive that is
//! pulled out or a device that loses power leaves whole files or none. [`Meter::stop`] ends a run
//! at the next file; what failed first is kept ([`Drive::why`]) and told to the log.
//!
//! The files read last stay open ([`OPEN`]).

use bytes::Bytes;
use rustic_core::{BytesList, ErrorKind, FileType, Id, ReadBackend, RusticError, RusticResult};
use rustic_core::{RepositoryBackends, WriteBackend};
use rustix::fs::{flock, FlockOperation};
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Files that stay open for the next piece, twice as many as threads read. A pack holds 16 MiB and
/// more in many pieces, they are asked for one by one, and the kernel reads a file of that size as
/// a whole when it is opened. Opened for every piece, 42 MB came back at the price of 4 GB (CI,
/// 25.12.2026) – on a stick, minutes.
const OPEN: usize = 8;

/// How far a run is, and whether it shall end.
#[derive(Debug, Default)]
pub struct Meter {
    /// Bytes to look at; 0: not known yet.
    pub total: AtomicU64,
    /// Bytes looked at.
    pub done: AtomicU64,
    /// The person wants it to end.
    pub stop: AtomicBool,
}

impl Meter {
    /// How far, from 0 to 1; `None`: not known yet.
    pub fn share(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        let done = self.done.load(Ordering::Relaxed);
        (total > 0).then(|| (done as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    /// An error once the person wants it to end.
    pub(crate) fn stopped(&self) -> io::Result<()> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err(io::ErrorKind::Interrupted.into()),
            false => Ok(()),
        }
    }
}

/// Somebody is at the backup as long as this is held. Two persons of a device can use the same one,
/// each in a session of their own; a process that ends lets go.
#[derive(Debug)]
pub struct Held(File);

impl Held {
    /// Nobody else is at it from now on. An error while somebody is; it is let go of then.
    pub fn alone(&self) -> io::Result<()> {
        flock(&self.0, FlockOperation::NonBlockingLockExclusive).map_err(io::Error::from)
    }
}

/// A backup's folder.
#[derive(Clone, Debug)]
pub struct Drive {
    dir: PathBuf,
    meter: Arc<Meter>,
    why: Arc<Mutex<Option<io::ErrorKind>>>,
    /// The open ones, the one used last at the end.
    open: Arc<Mutex<Vec<OpenPack>>>,
}

/// A pack that is held open, by its path.
type OpenPack = (PathBuf, Arc<File>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drive {
    /// The backup in `dir`.
    pub fn new(dir: &Path, meter: Arc<Meter>) -> Drive {
        Drive {
            dir: dir.to_owned(),
            meter,
            why: Arc::default(),
            open: Arc::default(),
        }
    }

    /// The library's handle of it.
    pub fn backends(&self) -> RepositoryBackends {
        RepositoryBackends::new(Arc::new(self.clone()), None)
    }

    /// How far the run on it is.
    pub fn meter(&self) -> Arc<Meter> {
        self.meter.clone()
    }

    /// Whether the backup is there: its drive is, and it was made.
    pub fn there(&self) -> bool {
        let config = std::fs::metadata(self.dir.join("config"));
        if let Err(e) = &config {
            eprintln!("ultar-backup: \"config\" on the drive: {e}");
        }
        config.is_ok_and(|c| c.is_file())
    }

    /// Comes to the backup, beside others who are at it. An error while somebody is at it alone.
    pub fn hold(&self) -> io::Result<Held> {
        let config = File::open(self.dir.join("config"))?;
        match flock(&config, FlockOperation::NonBlockingLockShared) {
            Err(rustix::io::Errno::WOULDBLOCK) => Err(io::ErrorKind::WouldBlock.into()),
            // (where nothing can be locked nobody is known to be at it)
            _ => Ok(Held(config)),
        }
    }

    /// The first thing that failed on the drive.
    pub fn why(&self) -> Option<io::ErrorKind> {
        *lock(&self.why)
    }

    fn path(&self, tpe: FileType, id: &Id) -> PathBuf {
        let name = id.to_hex();
        match tpe {
            FileType::Config => self.dir.join("config"),
            FileType::Pack => self.dir.join("data").join(&name[..2]).join(&*name),
            other => self.dir.join(other.dirname()).join(&*name),
        }
    }

    /// Keeps why something at `path` failed, and tells the log: the person reads a sentence
    /// ([`crate::fault::Fault`]) that cannot name every cause.
    fn told<T>(&self, path: &Path, result: io::Result<T>) -> RusticResult<T> {
        result.map_err(|e| {
            let mut why = lock(&self.why);
            if why.is_none() && e.kind() != io::ErrorKind::Interrupted {
                let place = path.strip_prefix(&self.dir).unwrap_or(path);
                eprintln!("ultar-backup: \"{}\" on the drive: {e}", place.display());
            }
            why.get_or_insert(e.kind());
            RusticError::with_source(ErrorKind::InputOutput, "the drive", e)
        })
    }

    fn list(&self, dir: &Path, found: &mut Vec<(Id, u32)>) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            // (a name that is no id: a file of the drive's own, one that was never finished)
            let id = name.to_str().filter(|n| n.len() == 64);
            let Some(id) = id.and_then(|n| n.parse::<Id>().ok()) else {
                continue;
            };
            let size = entry.metadata()?.len();
            found.push((id, u32::try_from(size).unwrap_or(u32::MAX)));
        }
        Ok(())
    }

    fn list_all(&self, tpe: FileType) -> io::Result<Vec<(Id, u32)>> {
        let mut found = Vec::new();
        if tpe == FileType::Config {
            if let Ok(meta) = std::fs::metadata(self.dir.join("config")) {
                found.push((Id::default(), meta.len() as u32));
            }
            return Ok(found);
        }
        let dir = self.dir.join(tpe.dirname());
        if tpe != FileType::Pack {
            self.list(&dir, &mut found)?;
            return Ok(found);
        }
        for part in std::fs::read_dir(dir)? {
            let part = part?;
            if part.file_type()?.is_dir() {
                self.list(&part.path(), &mut found)?;
            }
        }
        Ok(found)
    }

    fn write(&self, path: &Path, content: &BytesList) -> io::Result<()> {
        self.meter.stopped()?;
        self.close(path);
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(parent)?;
        let part = path.with_extension("part");
        let written = (|| {
            let mut file = File::create(&part)?;
            for piece in content.slice() {
                file.write_all(piece)?;
            }
            file.sync_all()?;
            std::fs::rename(&part, path)?;
            // the name too: a version is only named when everything it needs is on the drive
            File::open(parent)?.sync_all()
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        written
    }

    fn erase(&self, tpe: FileType, path: &Path) -> io::Result<()> {
        self.meter.stopped()?;
        self.close(path);
        std::fs::remove_file(path)?;
        match path.parent() {
            // the pieces a part of the index names go after it: it must not come back when the
            // drive is pulled out
            Some(dir) if tpe == FileType::Index => File::open(dir)?.sync_all(),
            _ => Ok(()),
        }
    }

    /// The file at `path`, open. Who wants one that is just being opened waits: it is read once.
    fn opened(&self, path: &Path) -> io::Result<Arc<File>> {
        let mut open = lock(&self.open);
        let file = match open.iter().position(|(p, _)| p == path) {
            Some(at) => open.remove(at).1,
            None => {
                // (the oldest goes first: the kernel holds each of them in memory)
                let rest = open.len().saturating_sub(OPEN - 1);
                open.drain(..rest);
                Arc::new(File::open(path)?)
            }
        };
        open.push((path.to_owned(), file.clone()));
        Ok(file)
    }

    /// The file at `path` gets another content, or goes.
    fn close(&self, path: &Path) {
        lock(&self.open).retain(|(p, _)| p != path);
    }

    fn piece(&self, path: &Path, offset: u32, length: u32) -> io::Result<Bytes> {
        self.meter.stopped()?;
        let file = self.opened(path)?;
        let mut piece = Vec::new();
        let room = piece.try_reserve_exact(length as usize);
        room.map_err(|_| io::ErrorKind::OutOfMemory)?;
        piece.resize(length as usize, 0);
        file.read_exact_at(&mut piece, offset.into())?;
        // Only who compares a pack with its checksums reads its end, and does so last. It makes
        // room by itself then: used last, it would push out one that another thread still reads.
        if u64::from(offset) + u64::from(length) >= file.metadata()?.len() {
            self.close(path);
        }
        Ok(piece.into())
    }
}

impl ReadBackend for Drive {
    fn location(&self) -> String {
        self.dir.display().to_string()
    }

    fn list_with_size(&self, tpe: FileType) -> RusticResult<Vec<(Id, u32)>> {
        self.told(&self.dir.join(tpe.dirname()), self.list_all(tpe))
    }

    fn read_full(&self, tpe: FileType, id: &Id) -> RusticResult<Bytes> {
        let path = self.path(tpe, id);
        let read = self.meter.stopped().and_then(|()| std::fs::read(&path));
        self.told(&path, read.map(Bytes::from))
    }

    fn read_partial(
        &self,
        tpe: FileType,
        id: &Id,
        _cacheable: bool,
        offset: u32,
        length: u32,
    ) -> RusticResult<Bytes> {
        let path = self.path(tpe, id);
        self.told(&path, self.piece(&path, offset, length))
    }

    fn warmup_path(&self, tpe: FileType, id: &Id) -> String {
        self.path(tpe, id).display().to_string()
    }
}

impl WriteBackend for Drive {
    fn create(&self) -> RusticResult<()> {
        let made = ["keys", "snapshots", "index", "data"]
            .iter()
            .try_for_each(|d| std::fs::create_dir_all(self.dir.join(d)));
        self.told(&self.dir, made)
    }

    fn write_bytes(
        &self,
        tpe: FileType,
        id: &Id,
        _cacheable: bool,
        content: BytesList,
    ) -> RusticResult<()> {
        let path = self.path(tpe, id);
        self.told(&path, self.write(&path, &content))
    }

    fn remove(&self, tpe: FileType, id: &Id, _cacheable: bool) -> RusticResult<()> {
        let path = self.path(tpe, id);
        self.told(&path, self.erase(tpe, &path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fault::{fault, Fault};

    fn drive(name: &str) -> Drive {
        let dir = std::env::temp_dir().join(format!("ultar-drive-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Drive::new(&dir, Arc::default())
    }

    fn id(n: u8) -> Id {
        format!("{n:02x}").repeat(32).parse().unwrap()
    }

    fn put(drive: &Drive, n: u8, bytes: &[u8]) {
        let content = Bytes::copy_from_slice(bytes).into();
        let written = drive.write_bytes(FileType::Pack, &id(n), false, content);
        written.unwrap();
    }

    fn get(drive: &Drive, n: u8, at: u32) -> Option<Bytes> {
        let read = drive.read_partial(FileType::Pack, &id(n), false, at, 2);
        read.ok()
    }

    #[test]
    fn a_file_is_opened_once_for_all_its_pieces_and_only_a_few_stay_open() {
        let d = drive("open");
        for n in 0..=OPEN as u8 {
            put(&d, n, b"abcdefgh");
        }
        assert_eq!(get(&d, 0, 0).unwrap(), "ab");
        // (its name is gone behind the drive's back: who opens it again finds nothing)
        std::fs::remove_file(d.path(FileType::Pack, &id(0))).unwrap();
        assert_eq!(get(&d, 0, 4).unwrap(), "ef");
        for n in 1..=OPEN as u8 {
            assert_eq!(get(&d, n, 2).unwrap(), "cd");
        }
        assert_eq!(lock(&d.open).len(), OPEN);
        assert_eq!(get(&d, 0, 4), None, "the oldest was closed");
        std::fs::remove_dir_all(&d.dir).unwrap();
    }

    #[test]
    fn a_file_read_to_its_end_makes_room_and_not_one_that_is_still_read() {
        let d = drive("end");
        put(&d, 0, b"abcdefgh");
        assert_eq!(get(&d, 0, 0).unwrap(), "ab");
        std::fs::remove_file(d.path(FileType::Pack, &id(0))).unwrap();
        // meanwhile other threads compare many others with their checksums
        for n in 1..=3 * OPEN as u8 {
            put(&d, n, b"abcdefgh");
            for at in [0, 2, 4, 6] {
                assert!(get(&d, n, at).is_some());
            }
        }
        assert_eq!(get(&d, 0, 2).unwrap(), "cd", "still open");
        assert_eq!(lock(&d.open).len(), 1);
        assert_eq!(get(&d, 0, 6).unwrap(), "gh");
        assert_eq!(get(&d, 0, 0), None, "closed after its end");
        std::fs::remove_dir_all(&d.dir).unwrap();
    }

    #[test]
    fn a_file_that_is_written_anew_or_removed_is_not_read_as_it_was() {
        let d = drive("anew");
        put(&d, 1, b"abcdef");
        assert_eq!(get(&d, 1, 0).unwrap(), "ab");
        put(&d, 1, b"ABCDEF");
        assert_eq!(get(&d, 1, 0).unwrap(), "AB");
        d.remove(FileType::Pack, &id(1), false).unwrap();
        assert_eq!(get(&d, 1, 0), None);
        std::fs::remove_dir_all(&d.dir).unwrap();
    }

    #[test]
    fn too_little_memory_is_not_a_drive_that_does_not_answer() {
        let of = |number: i32| {
            let d = drive("why");
            let failed = Err::<(), _>(io::Error::from_raw_os_error(number));
            let e = d.told(&d.dir.join("data"), failed).unwrap_err();
            fault(&d, &e)
        };
        let (enomem, eio, enospc) = (12, 5, 28);
        assert_eq!(of(enomem), Fault::Memory);
        assert_eq!(of(eio), Fault::Drive);
        assert_eq!(of(enospc), Fault::Full);
    }
}
