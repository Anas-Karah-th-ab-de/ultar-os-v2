//! The archive of an area inside its cell: unpacked without devices and set-id bits, and emptied.

use crate::fault::{Cause, Fault};
use std::path::{Path, PathBuf};

/// Top directories of an area whose insides a cell mounts itself.
const MOUNTED: [&str; 5] = ["proc", "sys", "dev", "run", "tmp"];

/// Whether `path` (an entry of an archive) is unpacked: relative, normal, not the
/// root itself, not inside a directory a cell mounts.
pub fn entry_ok(path: &Path) -> bool {
    use std::path::Component;
    let mut parts = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            _ => return false,
        }
    }
    match parts.as_slice() {
        [] => false,
        [first, _, ..] if MOUNTED.contains(&first.as_str()) => false,
        _ => true,
    }
}

/// Unpacks the gzip'ed tar `archive` into `into` (in the unpacking cell: `/`). Owners are
/// kept when `owners` (root of the cell with `cell_chown`); device nodes, fifos and
/// sockets are left out; set-id bits are taken away. A damaged archive and a disk that does not
/// take the files are different faults ([`Fault::unpacking`]).
pub fn unpack(archive: &Path, into: &Path, owners: bool) -> Result<(), Fault> {
    let file = std::fs::File::open(archive)
        .map_err(|e| Fault::new(Cause::Cell, &format!("the archive is not open: {e}")))?;
    unpack_file(file, into, owners).map_err(|e| Fault::unpacking(&e))
}

/// A folder of the archive. Its owner, mode and time come when everything in it lies there: root of the
/// cell puts no file into a folder that only another user may enter, and each file would change its time.
struct Folder {
    at: PathBuf,
    mode: u32,
    owner: Option<(u32, u32)>,
    time: u64,
}

impl Folder {
    /// The folder `header` stands for, made at `at`; its owner is kept when `owners`.
    fn made(header: &tar::Header, at: PathBuf, owners: bool) -> std::io::Result<Folder> {
        std::fs::create_dir_all(&at)?;
        let id = |n: u64| u32::try_from(n).map_err(|_| std::io::ErrorKind::InvalidData);
        let owner = match owners {
            true => Some((id(header.uid()?)?, id(header.gid()?)?)),
            false => None,
        };
        Ok(Folder {
            at,
            mode: header.mode()? & 0o7777,
            owner,
            time: header.mtime()?,
        })
    }

    /// Everything in it lies there.
    fn close(&self) -> std::io::Result<()> {
        use rustix::fs::{chown, utimensat, AtFlags, Gid, Timespec, Timestamps, Uid, CWD};
        use std::os::unix::fs::PermissionsExt;
        let time = Timespec {
            tv_sec: i64::try_from(self.time).unwrap_or(i64::MAX),
            tv_nsec: 0,
        };
        let times = Timestamps {
            last_access: time,
            last_modification: time,
        };
        utimensat(CWD, &self.at, &times, AtFlags::empty())?;
        let owned = || match self.owner {
            Some((user, group)) => chown(
                &self.at,
                Some(Uid::from_raw(user)),
                Some(Gid::from_raw(group)),
            ),
            None => Ok(()),
        };
        // (another user's: the owner last, root of the cell changes nothing of it after that)
        let foreign = self.owner.is_some_and(|(user, _)| user != 0);
        if !foreign {
            owned()?;
        }
        std::fs::set_permissions(&self.at, std::fs::Permissions::from_mode(self.mode))?;
        if foreign {
            owned()?;
        }
        Ok(())
    }
}

fn unpack_file(file: std::fs::File, into: &Path, owners: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let gz = flate2::read::GzDecoder::new(std::io::BufReader::with_capacity(1 << 20, file));
    let mut ar = tar::Archive::new(gz);
    ar.set_preserve_permissions(true);
    ar.set_preserve_ownerships(owners);
    ar.set_preserve_mtime(true);
    ar.set_unpack_xattrs(false);
    if owners {
        // the area's root belongs to root, as every directory in it
        rustix::fs::chown(
            into,
            Some(rustix::fs::Uid::ROOT),
            Some(rustix::fs::Gid::ROOT),
        )?;
    }
    let mut folders = Vec::new();
    for entry in ar.entries()? {
        let mut e = entry?;
        let kind = e.header().entry_type();
        if !(kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link()) {
            continue;
        }
        let path = e.path()?.into_owned();
        if !entry_ok(&path) {
            continue;
        }
        if kind.is_dir() {
            folders.push(Folder::made(e.header(), into.join(&path), owners)?);
            continue;
        }
        if !e.unpack_in(into)? {
            return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
        }
        if kind.is_file() {
            let at = into.join(&path);
            let mode = std::fs::symlink_metadata(&at)?.permissions().mode();
            if mode & 0o6000 != 0 {
                std::fs::set_permissions(&at, std::fs::Permissions::from_mode(mode & 0o1777))?;
            }
        }
    }
    // the innermost first
    folders.sort_by(|a, b| b.at.cmp(&a.at));
    folders.iter().try_for_each(Folder::close)
}

/// How one entry goes: a file or link, or (`true`) a directory that is empty by then.
type Remove<'a> = &'a dyn Fn(&Path, bool) -> std::io::Result<()>;

/// What did not go, and the first refusal.
#[derive(Default)]
struct Stayed {
    entries: u64,
    first: Option<(PathBuf, std::io::Error)>,
}

impl Stayed {
    fn note(&mut self, at: &Path, e: std::io::Error) {
        self.entries += 1;
        self.first.get_or_insert_with(|| (at.to_owned(), e));
    }
}

/// Empties `dir` (in the cell that clears an area). An entry that refuses does not keep the others:
/// all that can go goes, so the next try has less to do.
pub fn empty(dir: &Path) -> Result<(), Fault> {
    empty_with(dir, &|at, is_dir| {
        if is_dir {
            std::fs::remove_dir(at)
        } else {
            std::fs::remove_file(at)
        }
    })
}

pub(super) fn empty_with(dir: &Path, remove: Remove<'_>) -> Result<(), Fault> {
    let mut stayed = Stayed::default();
    remove_below(dir, remove, &mut stayed);
    let Some((at, e)) = &stayed.first else {
        return Ok(());
    };
    let fault = Fault::writing(e);
    let said = format!(
        "{} entries stay, first {}: {}",
        stayed.entries,
        at.display(),
        fault.said
    );
    Err(Fault::new(fault.cause, &said))
}

/// `dir` is root's from now on: root of the cell empties no folder that only another user may enter. (Where
/// that is refused, the folder says so itself.)
fn take(dir: &Path) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let closed = |m: std::fs::Metadata| m.uid() != 0 || m.mode() & 0o700 != 0o700;
    if std::fs::symlink_metadata(dir).is_ok_and(closed) {
        let (user, group) = (rustix::fs::Uid::ROOT, rustix::fs::Gid::ROOT);
        let _ = rustix::fs::chown(dir, Some(user), Some(group));
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
}

fn remove_below(dir: &Path, remove: Remove<'_>, stayed: &mut Stayed) {
    take(dir);
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return stayed.note(dir, e),
    };
    for entry in entries {
        let (at, kind) = match entry {
            Ok(e) => (e.path(), e.file_type()),
            Err(e) => return stayed.note(dir, e),
        };
        let before = stayed.entries;
        // (what cannot be told is tried as a file: a directory refuses that)
        let is_dir = kind.is_ok_and(|k| k.is_dir());
        if is_dir {
            remove_below(&at, remove, stayed);
        }
        if stayed.entries > before {
            continue; // it still holds something
        }
        if let Err(e) = remove(&at, is_dir) {
            stayed.note(&at, e);
        }
    }
}
