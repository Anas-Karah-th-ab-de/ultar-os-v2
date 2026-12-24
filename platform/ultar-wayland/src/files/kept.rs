//! The files the person chose, as the app sees them. A program from another system wants a path;
//! the launcher gives an open file. So each file gets a copy in a folder of its own in the app's
//! data, and when the app has saved there, the content goes back into the person's file – whole,
//! through the launcher's `save_begin`/`save_end` (the person's file is never half written).

use rustix::fs::{fcntl_getfl, OFlags};
use std::fs::{DirBuilder, File, OpenOptions, Permissions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Largest file that is copied for the app.
pub const MAX_FILE: u64 = 1 << 30;
/// The copy must have stayed the same for this long before it goes back.
const CALM: Duration = Duration::from_millis(800);
/// Pause after a save that failed.
const AGAIN: Duration = Duration::from_secs(5);
/// Where the copies lie, below the app's home.
const FOLDER: &str = ".ultar-files";
/// Where a copy goes that could not be saved into the person's file.
const UNSAVED: &str = "Ultar-unsaved";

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
}

fn copy(from: &mut dyn Read, to: &mut File) -> std::io::Result<u64> {
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0;
    loop {
        let n = from.read(&mut buffer)?;
        if n == 0 {
            return Ok(total);
        }
        to.write_all(&buffer[..n])?;
        total += n as u64;
        if total > MAX_FILE {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
    }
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
    /// whose content never reached the person's file is kept in [`UNSAVED`].
    pub fn new(home: &Path) -> std::io::Result<Self> {
        let root = home.join(FOLDER);
        let copies = Self {
            home: home.to_owned(),
            root,
            kept: Vec::new(),
            last: 0,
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
            let known = std::fs::read_to_string(mark(&folder)).unwrap_or_default();
            let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
            for file in files.filter(|_| known != "read-only") {
                let state = stamp(&file.path());
                if state.is_some() && format!("{state:?}") != known {
                    copies.keep_unsaved(&file.path());
                }
            }
            remove(&folder);
        }
        let _ = std::fs::remove_dir_all(&copies.root);
        DirBuilder::new().mode(0o700).create(&copies.root)?;
        Ok(copies)
    }

    fn keep_unsaved(&self, path: &Path) {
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
        if let Some(free) = free {
            if std::fs::rename(path, &free).is_ok() {
                eprintln!("ultar-wayland: not saved, kept as {}", free.display());
            }
        }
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
            Self::fill(&mut file, &path)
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

    fn fill(file: &mut File, path: &Path) -> std::io::Result<()> {
        if file.metadata()?.len() > MAX_FILE {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        let mut options = OpenOptions::new();
        let mut own = options
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        copy(file, &mut own).map(drop)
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
    /// app's data.
    pub fn finish(&mut self, saver: &mut dyn Saver) {
        self.save(saver, true);
        for kept in std::mem::take(&mut self.kept) {
            let state = stamp(&kept.path);
            if kept.writable && state.is_some() && state != kept.saved {
                self.keep_unsaved(&kept.path);
            }
            remove(&kept.folder);
        }
        let _ = std::fs::remove_dir_all(&self.root);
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
            let copied = from.is_ok_and(|mut from| copy(&mut from, to).is_ok());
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
