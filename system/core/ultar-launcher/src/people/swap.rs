//! Moving one person's things out of the way and another's in place, by name only (`rename`):
//! nothing is copied, so it takes a moment whatever lies there.
//!
//! The two folders in place – the file areas and the apps' data – stay where they are; what
//! changes hands are their **entries**. The folders themselves lie in a directory of root's,
//! which the launcher cannot write (its right over files is bounded to its own and the apps',
//! SECURITY-AUDIT V-06), and services that watch them keep looking at the same folder.
//!
//! An entry is moved in one step of the file system; [`super::journal`] says whose entries lie
//! in place meanwhile. Before that file says "the other person's", the folder must be empty:
//! [`move_all`] looks again and fails rather than leave one behind.

use crate::datadir::{ensure_private_dir, DirError};
use rustix::fs::{fsync, open, openat, renameat, statat, unlinkat, AtFlags, Dir, FileType, Mode};
use rustix::fs::{mkdirat, OFlags};
use rustix::io::Errno;
use std::ffi::{CStr, CString};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The file areas in a person's own folder.
pub const AREAS: &str = "areas";
/// The apps' data in a person's own folder.
pub const APPDATA: &str = "appdata";
/// Where an entry goes that stands in the way of the same name (it belongs to the same
/// person; nothing is ever overwritten).
const ASIDE: &str = "aside";
/// How often [`move_all`] looks whether something is left.
const PASSES: usize = 4;
/// Names tried for an entry put aside.
const MAX_NAMES: u32 = 1000;

/// Called before every change on the disk; the tests end the process there.
pub type Step<'a> = &'a mut dyn FnMut();

/// The two folders whose entries are those of the person in front.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InPlace {
    /// The file areas (`None`: the launcher has none).
    pub areas: Option<PathBuf>,
    /// The apps' data.
    pub appdata: PathBuf,
}

impl InPlace {
    /// Makes a folder that is missing (a new device; a folder that is there stays as it is).
    pub fn ensure(&self) -> io::Result<()> {
        for (dir, _) in self.pairs() {
            if std::fs::symlink_metadata(dir).is_err() {
                private(dir)?;
            }
        }
        Ok(())
    }

    /// Each folder with its name in a person's own folder.
    fn pairs(&self) -> impl Iterator<Item = (&Path, &'static str)> {
        let areas = self.areas.as_deref().map(|dir| (dir, AREAS));
        areas.into_iter().chain([(self.appdata.as_path(), APPDATA)])
    }
}

fn refused(error: DirError) -> io::Error {
    match error {
        DirError::Io(kind) => kind.into(),
        DirError::NotADirectory | DirError::Untrusted => io::ErrorKind::PermissionDenied.into(),
    }
}

/// Makes sure `dir` is a folder only the launcher reaches (`0700`, made when missing).
pub fn private(dir: &Path) -> io::Result<()> {
    ensure_private_dir(dir).map_err(refused)?;
    let open_to_others = std::fs::symlink_metadata(dir)?.permissions().mode() & 0o077 != 0;
    if open_to_others {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The own folder of the person `uid` below `root`.
pub fn home(root: &Path, uid: u32) -> io::Result<PathBuf> {
    let home = root.join(uid.to_string());
    private(&home)?;
    Ok(home)
}

/// Puts what is in place away, into the own folder of the person `uid`.
pub fn out(root: &Path, place: &InPlace, uid: u32, step: Step<'_>) -> io::Result<usize> {
    step();
    let home = home(root, uid)?;
    let mut moved = 0;
    for (dir, name) in place.pairs() {
        let to = home.join(name);
        private(&to)?;
        moved += move_all(dir, &to, &home, step)?;
    }
    sync(&home)?;
    sync(root)?;
    Ok(moved)
}

/// Puts what lies in the own folder of the person `uid` in place (nothing for a person who was
/// never here).
pub fn into(root: &Path, place: &InPlace, uid: u32, step: Step<'_>) -> io::Result<usize> {
    let home = home(root, uid)?;
    let mut moved = 0;
    for (dir, name) in place.pairs() {
        let from = home.join(name);
        match std::fs::symlink_metadata(&from) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
            Ok(_) => moved += move_all(&from, dir, &home, step)?,
        }
    }
    Ok(moved)
}

fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC
}

fn sync(dir: &Path) -> io::Result<()> {
    let fd = open(dir, dir_flags(), Mode::empty())?;
    Ok(fsync(&fd)?)
}

/// Every name in `dir`; an entry that cannot be read is an error, never left out.
fn names(dir: &OwnedFd) -> io::Result<Vec<CString>> {
    let mut all = Vec::new();
    for entry in Dir::read_from(dir)? {
        let name = entry?.file_name().to_owned();
        if !matches!(name.to_bytes(), b"." | b"..") {
            all.push(name);
        }
    }
    Ok(all)
}

/// Moves every entry of `from` to `to` and writes both folders down; fails when one is left.
fn move_all(from: &Path, to: &Path, home: &Path, step: Step<'_>) -> io::Result<usize> {
    let src = open(from, dir_flags(), Mode::empty())?;
    let dst = open(to, dir_flags(), Mode::empty())?;
    let mut moved = 0;
    for _ in 0..PASSES {
        let names = names(&src)?;
        if names.is_empty() {
            fsync(&src)?;
            fsync(&dst)?;
            return Ok(moved);
        }
        for name in &names {
            make_room(&dst, name, home, step)?;
            step();
            move_one(&src, &dst, name)?;
            moved += 1;
        }
    }
    Err(io::ErrorKind::DirectoryNotEmpty.into())
}

fn move_one(src: &OwnedFd, dst: &OwnedFd, name: &CStr) -> io::Result<()> {
    match renameat(src, name, dst, name) {
        // a link planted among the folders is nobody's: the Ultar kernel does not move it, and
        // no reader follows one there
        Err(Errno::XDEV) if kind_at(src, name) == Some(FileType::Symlink) => {
            Ok(unlinkat(src, name, AtFlags::empty())?)
        }
        done => Ok(done?),
    }
}

fn kind_at(dir: &OwnedFd, name: &CStr) -> Option<FileType> {
    let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
    Some(FileType::from_raw_mode(stat.st_mode))
}

/// Frees `name` in `dst`: an empty folder there goes, anything else is put aside in the
/// person's own folder. Only leftovers can be there – both belong to the same person.
fn make_room(dst: &OwnedFd, name: &CStr, home: &Path, step: Step<'_>) -> io::Result<()> {
    if kind_at(dst, name).is_none() {
        return Ok(());
    }
    step();
    if unlinkat(dst, name, AtFlags::REMOVEDIR).is_ok() {
        return Ok(());
    }
    let own = open(home, dir_flags(), Mode::empty())?;
    match mkdirat(&own, ASIDE, Mode::from_raw_mode(0o700)) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(error) => return Err(error.into()),
    }
    let flags = dir_flags() | OFlags::NOFOLLOW;
    let aside = openat(&own, ASIDE, flags, Mode::empty())?;
    for n in 1..MAX_NAMES {
        let mut free = name.to_bytes().to_vec();
        free.extend_from_slice(format!(".{n}").as_bytes());
        let free = CString::new(free).map_err(|_| io::ErrorKind::InvalidInput)?;
        if kind_at(&aside, &free).is_none() {
            return Ok(renameat(dst, name, &aside, &free)?);
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
#[path = "swap_tests.rs"]
mod tests;
