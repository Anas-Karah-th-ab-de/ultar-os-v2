//! A folder on a drive as the place the backup lies in (what `rustic_core` calls a backend). The
//! layout is restic's: `config`, `keys/`, `snapshots/`, `index/`, `data/<2 hex>/`.
//!
//! Every file is written under a temporary name, synced and then given its name: a drive that is
//! pulled out or a device that loses power leaves whole files or none. [`Meter::stop`] ends a run
//! at the next file; why something failed is kept ([`Drive::why`]), the library's errors are for
//! logs.

use bytes::Bytes;
use rustic_core::{BytesList, ErrorKind, FileType, Id, ReadBackend, RusticError, RusticResult};
use rustic_core::{RepositoryBackends, WriteBackend};
use rustix::fs::{flock, FlockOperation};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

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
}

impl Drive {
    /// The backup in `dir`.
    pub fn new(dir: &Path, meter: Arc<Meter>) -> Drive {
        Drive {
            dir: dir.to_owned(),
            meter,
            why: Arc::default(),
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
        self.dir.join("config").is_file()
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
        *self.why.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn path(&self, tpe: FileType, id: &Id) -> PathBuf {
        let name = id.to_hex();
        match tpe {
            FileType::Config => self.dir.join("config"),
            FileType::Pack => self.dir.join("data").join(&name[..2]).join(&*name),
            other => self.dir.join(other.dirname()).join(&*name),
        }
    }

    fn told<T>(&self, result: io::Result<T>) -> RusticResult<T> {
        result.map_err(|e| {
            let mut why = self.why.lock().unwrap_or_else(PoisonError::into_inner);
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

    fn erase(&self, tpe: FileType, id: &Id) -> io::Result<()> {
        self.meter.stopped()?;
        let path = self.path(tpe, id);
        std::fs::remove_file(&path)?;
        match path.parent() {
            // the pieces a part of the index names go after it: it must not come back when the
            // drive is pulled out
            Some(dir) if tpe == FileType::Index => File::open(dir)?.sync_all(),
            _ => Ok(()),
        }
    }

    fn piece(&self, path: &Path, offset: u32, length: u32) -> io::Result<Bytes> {
        self.meter.stopped()?;
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(offset.into()))?;
        let mut piece = vec![0; length as usize];
        file.read_exact(&mut piece)?;
        Ok(piece.into())
    }
}

impl ReadBackend for Drive {
    fn location(&self) -> String {
        self.dir.display().to_string()
    }

    fn list_with_size(&self, tpe: FileType) -> RusticResult<Vec<(Id, u32)>> {
        self.told(self.list_all(tpe))
    }

    fn read_full(&self, tpe: FileType, id: &Id) -> RusticResult<Bytes> {
        let read = self.meter.stopped();
        let read = read.and_then(|()| std::fs::read(self.path(tpe, id)));
        self.told(read.map(Bytes::from))
    }

    fn read_partial(
        &self,
        tpe: FileType,
        id: &Id,
        _cacheable: bool,
        offset: u32,
        length: u32,
    ) -> RusticResult<Bytes> {
        self.told(self.piece(&self.path(tpe, id), offset, length))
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
        self.told(made)
    }

    fn write_bytes(
        &self,
        tpe: FileType,
        id: &Id,
        _cacheable: bool,
        content: BytesList,
    ) -> RusticResult<()> {
        self.told(self.write(&self.path(tpe, id), &content))
    }

    fn remove(&self, tpe: FileType, id: &Id, _cacheable: bool) -> RusticResult<()> {
        self.told(self.erase(tpe, id))
    }
}
