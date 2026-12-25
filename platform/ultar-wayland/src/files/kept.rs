//! The files the person chose, as the app sees them. A program from another system wants a path;
//! the launcher gives an open file. So each file gets a copy in a folder of its own in the app's
//! data, and when the app has saved there, the content goes back into the person's file – whole,
//! through the launcher's `save_begin`/`save_end` (the person's file is never half written).

use rustix::fs::{copy_file_range, fcntl_getfl, statvfs, OFlags};
use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::{UNSAVED, UNSAVED_LIST};

/// Bytes copied at a time: a file of any size needs no more memory than this.
const PIECE: usize = 1 << 20;
/// Room on the disk that a copy leaves free.
const RESERVE: u64 = 256 << 20;
/// The copy must have stayed the same for this long before it goes back.
const CALM: Duration = Duration::from_millis(800);
/// Pause after a save that failed.
const AGAIN: Duration = Duration::from_secs(5);
/// Where the copies lie, below the app's home.
const FOLDER: &str = ".ultar-files";

/// What tells one state of a file from another.
type Stamp = (u64, u64, i64, i64);

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let when = (meta.mtime(), meta.mtime_nsec());
    meta.is_file()
        .then(|| (meta.ino(), meta.size(), when.0, when.1))
}

/// Saves whole into the person's file; the new descriptor of that file on success.
pub trait Saver {
    /// `write` puts the content into the copy it gets; `false` gives the save up.
    fn save(&mut self, proof: &File, write: &mut dyn FnMut(&mut File) -> bool) -> Option<File>;
}

struct Kept {
    folder: PathBuf,
    path: PathBuf,
    /// The person's file, open: the proof for the launcher.
    proof: File,
    writable: bool,
    /// The state the person's file has (`None`: the app has not written yet).
    saved: Option<Stamp>,
    /// The state seen last, and since when.
    seen: (Option<Stamp>, Instant),
    not_before: Instant,
}

/// The copies of this run.
pub struct Copies {
    home: PathBuf,
    root: PathBuf,
    kept: Vec<Kept>,
    last: u32,
    /// Something in `root` could be put nowhere else: it stays for the next run.
    stays: bool,
    /// Work an earlier run left lies in [`UNSAVED`] now.
    found: bool,
    /// The program ended: a copy that is still being made for it is given up.
    stop: Arc<AtomicBool>,
    /// The program was ended in the middle of its work.
    cut: Arc<AtomicBool>,
}

/// Copies the rest of `from` to `to`, by the kernel itself where it can; `stop` breaks it off.
fn copy(from: &mut File, to: &mut File, stop: Option<&AtomicBool>) -> std::io::Result<()> {
    let mut piece = Vec::new();
    loop {
        if stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            return Err(ErrorKind::ConnectionAborted.into());
        }
        if piece.is_empty() {
            match copy_file_range(&*from, None, &*to, None, 64 * PIECE) {
                Ok(n) if n > 0 => continue,
                // the end, or the kernel cannot: the plain way goes on from here
                _ => piece = vec![0; PIECE],
            }
        }
        match from.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(n) => to.write_all(&piece[..n])?,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Whether a copy of `size` bytes fits below `folder` and leaves the disk some room.
fn fits(folder: &Path, size: u64) -> bool {
    statvfs(folder).map_or(true, |disk| {
        disk.f_bavail.saturating_mul(disk.f_frsize) >= size.saturating_add(RESERVE)
    })
}

/// Removes `folder` also when it was made read-only.
fn remove(folder: &Path) {
    let _ = std::fs::set_permissions(folder, Permissions::from_mode(0o700));
    let _ = std::fs::remove_dir_all(folder);
}

fn mark(folder: &Path) -> PathBuf {
    folder.with_extension("saved")
}

impl Copies {
    /// Below `home`. What an earlier run left (its cell was ended hard) is tidied up; a copy
    /// whose content never reached the person's file is kept in [`UNSAVED`]. Where that cannot be
    /// (a full disk) it stays for the next run.
    pub fn new(home: &Path) -> std::io::Result<Self> {
        let root = home.join(FOLDER);
        let mut copies = Self {
            home: home.to_owned(),
            root,
            kept: Vec::new(),
            last: 0,
            stays: false,
            found: false,
            stop: Arc::default(),
            cut: Arc::default(),
        };
        for entry in std::fs::read_dir(&copies.root)
            .into_iter()
            .flatten()
            .flatten()
        {
            let folder = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            // each copy has a folder with a number (the questions of Windows programs have none)
            let name = entry.file_name();
            let Some(number) = name.to_str().and_then(|n| n.parse().ok()) else {
                remove(&folder);
                continue;
            };
            let known = std::fs::read_to_string(mark(&folder)).unwrap_or_default();
            let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
            let mut safe = true;
            for file in files.filter(|_| known != "read-only") {
                let state = stamp(&file.path());
                if state.is_some() && format!("{state:?}") != known {
                    let kept = copies.keep_unsaved(&file.path());
                    (safe, copies.found) = (safe && kept, copies.found || kept);
                }
            }
            match safe {
                true => remove(&folder),
                false => (copies.stays, copies.last) = (true, copies.last.max(number)),
            }
        }
        if !copies.stays {
            let _ = std::fs::remove_dir_all(&copies.root);
            DirBuilder::new().mode(0o700).create(&copies.root)?;
        }
        Ok(copies)
    }

    /// `false`: it could not be put there and lies where it was.
    fn keep_unsaved(&self, path: &Path) -> bool {
        let to = self.home.join(UNSAVED);
        let _ = std::fs::create_dir_all(&to);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let free = (1..1000)
            .map(|n| {
                to.join(if n == 1 {
                    name.to_string()
                } else {
                    format!("{n} {name}")
                })
            })
            .find(|p| std::fs::symlink_metadata(p).is_err());
        let kept = free.filter(|free| std::fs::rename(path, free).is_ok());
        let place = kept.as_deref().unwrap_or(path);
        eprintln!("ultar-wayland: not saved, kept as {}", place.display());
        if let Some(name) = kept.as_deref().and_then(Path::file_name) {
            self.list(&name.to_string_lossy());
        }
        kept.is_some()
    }

    /// Puts `name` on the list from which the launcher tells the person.
    fn list(&self, name: &str) {
        let mut list = OpenOptions::new();
        let list = list.append(true).create(true).mode(0o600);
        // a line is a name: no name is two
        let line = name.replace(char::is_control, "?") + "\n";
        let list = list.open(self.home.join(UNSAVED_LIST));
        let _ = list.and_then(|mut list| list.write_all(line.as_bytes()));
    }

    /// Whether work an earlier run left lies in [`UNSAVED`] since this start.
    pub fn found(&self) -> bool {
        self.found
    }

    /// The folder they lie in.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Set, it breaks off the copy that is being made.
    pub fn stop(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }

    /// Set before the end: what the program wrote last may be half a file.
    pub fn cut(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cut)
    }

    /// Whether any copy is watched.
    pub fn any(&self) -> bool {
        !self.kept.is_empty()
    }

    /// The path under which the app finds the chosen file `name`. `new`: one to save into – the
    /// app makes it itself.
    pub fn add(&mut self, name: &str, mut file: File, new: bool) -> std::io::Result<PathBuf> {
        self.last += 1;
        let folder = self.root.join(self.last.to_string());
        DirBuilder::new().mode(0o700).create(&folder)?;
        let path = folder.join(name);
        let flags = fcntl_getfl(&file)?;
        let writable = new || flags & OFlags::RWMODE == OFlags::RDWR;
        let filled = if new {
            Ok(())
        } else {
            Self::fill(&mut file, &path, &self.stop)
        };
        if let Err(e) = filled {
            remove(&folder);
            return Err(e);
        }
        if !writable {
            // the app must see that it cannot save here, and ask for another place
            let _ = std::fs::write(mark(&folder), "read-only");
            std::fs::set_permissions(&path, Permissions::from_mode(0o400))?;
            std::fs::set_permissions(&folder, Permissions::from_mode(0o500))?;
        }
        let saved = stamp(&path);
        let kept = Kept {
            folder,
            path: path.clone(),
            proof: file,
            writable,
            saved,
            seen: (saved, Instant::now()),
            not_before: Instant::now(),
        };
        if writable {
            kept.note();
        }
        self.kept.push(kept);
        Ok(path)
    }

    fn fill(file: &mut File, path: &Path, stop: &AtomicBool) -> std::io::Result<()> {
        if !fits(path.parent().unwrap_or(path), file.metadata()?.len()) {
            return Err(ErrorKind::StorageFull.into());
        }
        let mut options = OpenOptions::new();
        let mut own = options
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        copy(file, &mut own, Some(stop))
    }

    /// Takes what the app saved into the person's files. `all`: at once (the app ended).
    pub fn save(&mut self, saver: &mut dyn Saver, all: bool) {
        let now = Instant::now();
        for kept in self.kept.iter_mut().filter(|k| k.writable) {
            let state = stamp(&kept.path);
            if state != kept.seen.0 {
                kept.seen = (state, now);
            }
            let calm = now.duration_since(kept.seen.1) >= CALM && now >= kept.not_before;
            if state.is_none() || state == kept.saved || !(calm || all) {
                continue;
            }
            if !kept.save(saver, state) {
                kept.not_before = now + AGAIN;
            }
        }
    }

    /// The app ended: the last saves, then the copies go. What could not be saved stays in the
    /// app's data, and so does what an app wrote in the moment in which it was ended: half a file
    /// never takes the place of the person's.
    pub fn finish(&mut self, saver: &mut dyn Saver) {
        self.save(saver, !self.cut.load(Ordering::Relaxed));
        for kept in std::mem::take(&mut self.kept) {
            let state = stamp(&kept.path);
            let unsaved = kept.writable && state.is_some() && state != kept.saved;
            match !unsaved || self.keep_unsaved(&kept.path) {
                true => remove(&kept.folder),
                false => self.stays = true,
            }
        }
        if !self.stays {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

impl Kept {
    fn note(&self) {
        let _ = std::fs::write(mark(&self.folder), format!("{:?}", self.saved));
    }

    fn save(&mut self, saver: &mut dyn Saver, state: Option<Stamp>) -> bool {
        let path = &self.path;
        let mut write = |to: &mut File| {
            let from = File::open(path);
            let copied = from.is_ok_and(|mut from| copy(&mut from, to, None).is_ok());
            // changed meanwhile: not whole, the next round takes it
            copied && to.sync_all().is_ok() && stamp(path) == state
        };
        let Some(file) = saver.save(&self.proof, &mut write) else {
            return false;
        };
        self.proof = file;
        self.saved = state;
        self.note();
        true
    }
}
