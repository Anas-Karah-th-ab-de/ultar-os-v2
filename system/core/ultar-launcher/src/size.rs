//! How much room an installed app takes: its program and its own data (`launcher.list`,
//! `AppStatus::size_bytes`; its data alone: `launcher.about`).
//!
//! * Only the app's own folders are walked: its program directory
//!   ([`crate::programs::dir`]), its data directory and what it published. Every folder is
//!   opened relative to its parent and never through a link, so an app that plants a link
//!   (or swaps a folder for one while the walk runs) gets nothing outside counted; the walk
//!   stays on the file system of the folder it began in.
//! * The number is the sum of the lengths of the regular files (a file with holes counts
//!   with its length, a file with two names twice).
//! * The walk is bounded ([`Limits`]: entries, time, depth). A walk that hits a bound, or a
//!   folder that cannot be read, gives **no** number rather than a part of one.
//! * An app without a program directory of the launcher (an app of another system, a
//!   launcher without `programs_root`) gets no number: its data alone would not be "the
//!   app's size". A package whose program is part of the system image counts with what its
//!   package unpacked and its data – not with the program in the image. That sum says little
//!   (a note of 42 bytes and the data), so `launcher.about` tells of such an app what its data
//!   alone takes ([`Taken::data`]).
//! * Results are kept ([`Sizes`]): for an app that does not run until it is installed,
//!   removed or ended again (nobody else writes its folders), for a running app and for a
//!   failed walk [`KEEP`]. One `launcher.list` spends at most [`LIST_TIME`] measuring; what
//!   it did not reach is measured by a later call.

use crate::appid::AppId;
use crate::launcher::{lock, Core, Launcher};
use rustix::fs::{fstat, open, openat, statat, AtFlags, Dir, FileType, Mode, OFlags};
use rustix::io::Errno;
use std::collections::BTreeMap;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the size of a running app (and a walk without a result) is kept.
pub const KEEP: Duration = Duration::from_secs(30);
/// Most time one `launcher.list` spends measuring.
pub const LIST_TIME: Duration = Duration::from_millis(150);
/// Deepest folder below a root that is walked.
const MAX_DEPTH: usize = 32;

/// The bounds of one app's walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// Most entries looked at (files, folders, links – all of the app's roots together).
    pub entries: usize,
    /// Most time spent.
    pub time: Duration,
}

impl Limits {
    /// The bounds for an installed app.
    pub const APP: Self = Self {
        entries: 20_000,
        time: Duration::from_millis(100),
    };
}

/// The folders of one app that count.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Roots {
    /// Its program directory; without it there is no number.
    pub program: PathBuf,
    /// Its own data (data directory, published files); a missing one counts nothing.
    pub data: Vec<PathBuf>,
}

/// What one app takes, by whose it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Taken {
    /// Bytes below its program directory.
    pub program: u64,
    /// Bytes of its own data.
    pub data: u64,
}

impl Taken {
    /// Both together (`AppStatus::size_bytes`).
    pub fn sum(self) -> u64 {
        self.program.saturating_add(self.data)
    }
}

/// The bytes below `roots`, or `None`: the program is not a real directory, a bound of
/// `limits` was hit, or something could not be read.
pub fn measure(roots: &Roots, limits: Limits) -> Option<u64> {
    measure_parts(roots, limits).map(Taken::sum)
}

/// Like [`measure`], with the program and the data apart.
pub fn measure_parts(roots: &Roots, limits: Limits) -> Option<Taken> {
    let mut walk = Walk {
        left: limits.entries,
        deadline: Instant::now() + limits.time,
        bytes: 0,
    };
    if !walk.root(&roots.program)? {
        return None;
    }
    let program = std::mem::take(&mut walk.bytes);
    for root in &roots.data {
        walk.root(root)?;
    }
    Some(Taken {
        program,
        data: walk.bytes,
    })
}

fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

/// The entry went away or is not a folder (any more): nothing of it counts.
fn not_a_folder(error: Errno) -> bool {
    matches!(error, Errno::NOENT | Errno::LOOP | Errno::NOTDIR)
}

struct Walk {
    left: usize,
    deadline: Instant,
    bytes: u64,
}

impl Walk {
    /// Walks one root; `Some(false)`: it is no real directory (missing, a link, a file).
    fn root(&mut self, path: &Path) -> Option<bool> {
        match open(path, dir_flags(), Mode::empty()) {
            Ok(fd) => {
                let device = fstat(&fd).ok()?.st_dev;
                self.dir(&fd, device, 0).map(|()| true)
            }
            Err(error) if not_a_folder(error) => Some(false),
            Err(_) => None,
        }
    }

    fn dir(&mut self, fd: &OwnedFd, device: u64, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        for entry in Dir::read_from(fd).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            if self.left == 0 || Instant::now() >= self.deadline {
                return None;
            }
            self.left -= 1;
            let stat = match statat(fd, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(Errno::NOENT) => continue,
                Err(_) => return None,
            };
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::RegularFile => {
                    let length = u64::try_from(stat.st_size).unwrap_or(0);
                    self.bytes = self.bytes.saturating_add(length);
                }
                FileType::Directory if stat.st_dev == device => {
                    match openat(fd, name, dir_flags(), Mode::empty()) {
                        Ok(sub) => self.dir(&sub, device, depth + 1)?,
                        Err(error) if not_a_folder(error) => {}
                        Err(_) => return None,
                    }
                }
                _ => {}
            }
        }
        Some(())
    }
}

/// The sizes measured so far.
#[derive(Default)]
pub(crate) struct Sizes {
    /// Counts what was forgotten: a walk that began before does not come back.
    epoch: u64,
    known: BTreeMap<AppId, (Instant, Option<Taken>)>,
}

impl Sizes {
    /// The folders of `id` changed (installed, removed, its last instance ended).
    pub(crate) fn forget(&mut self, id: &AppId) {
        self.epoch += 1;
        self.known.remove(id);
    }

    /// Every app's data is another person's now.
    pub(crate) fn forget_all(&mut self) {
        self.epoch += 1;
        self.known.clear();
    }

    /// What is known about `id` and still holds (`live`: one of its instances runs).
    fn held(&self, id: &AppId, live: bool, now: Instant) -> Option<Option<Taken>> {
        let (at, taken) = self.known.get(id)?;
        let young = now.saturating_duration_since(*at) < KEEP;
        (young || (taken.is_some() && !live)).then_some(*taken)
    }
}

/// What one `launcher.list` (or `launcher.about`) still has to measure: place in the list, app,
/// folders.
pub(crate) struct Pending {
    pub(crate) epoch: u64,
    pub(crate) apps: Vec<(usize, AppId, Roots)>,
}

impl Core {
    /// What such a call begins with.
    pub(crate) fn pending_sizes(&self) -> Pending {
        Pending {
            epoch: self.sizes.epoch,
            apps: Vec::new(),
        }
    }

    /// What `id` takes if it is known and still holds; else `None`, with the app noted in
    /// `pending` as place `index` (unless the launcher holds no programs at all).
    pub(crate) fn size(
        &self,
        id: &AppId,
        index: usize,
        now: Instant,
        pending: &mut Pending,
    ) -> Option<Taken> {
        if let Some(taken) = self.sizes.held(id, self.live(id), now) {
            return taken;
        }
        let paths = &self.config.paths;
        let program = crate::programs::dir(paths.apps.programs_root.as_ref()?, id);
        let mut data = vec![paths.data_root.join(id.as_str())];
        data.extend(paths.apps.publish_root.iter().map(|r| r.join(id.as_str())));
        pending
            .apps
            .push((index, id.clone(), Roots { program, data }));
        None
    }
}

impl Launcher {
    /// Measures what `pending` names (not under the lock; at most [`LIST_TIME`]), tells `each`
    /// the place in the list with what was found there, and keeps it – unless a folder changed
    /// meanwhile.
    pub(crate) fn fill_sizes(
        &self,
        pending: Pending,
        now: Instant,
        mut each: impl FnMut(usize, Option<Taken>),
    ) {
        let deadline = now + LIST_TIME;
        let mut measured = Vec::new();
        for (index, id, roots) in pending.apps {
            if Instant::now() >= deadline {
                break;
            }
            let taken = measure_parts(&roots, Limits::APP);
            each(index, taken);
            measured.push((id, taken));
        }
        if measured.is_empty() {
            return;
        }
        let mut core = lock(&self.core);
        if core.sizes.epoch == pending.epoch {
            let at = Instant::now();
            for (id, taken) in measured {
                core.sizes.known.insert(id, (at, taken));
            }
        }
    }
}

#[cfg(test)]
#[path = "size_tests.rs"]
mod tests;
