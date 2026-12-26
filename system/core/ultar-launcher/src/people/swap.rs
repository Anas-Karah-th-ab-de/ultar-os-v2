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
//! [`move_all`] looks again and fails rather than leave one behind – and says which one it was
//! ([`Stuck`]). What only running programs need, the sockets and pipes among an app's files,
//! never keeps a person from signing in ([`move_one`]).

use crate::datadir::{ensure_private_dir, DirError};
use crate::store::StateError;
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
/// Most entries of one folder looked at for sockets and pipes, and how deep.
const LOOKED: usize = 200_000;
const DEPTH: usize = 64;

/// Called before every change on the disk; the tests end the process there.
pub type Step<'a> = &'a mut dyn FnMut();

/// Why things could not be moved.
#[derive(Debug)]
pub struct Stuck {
    /// The folder ([`AREAS`], [`APPDATA`]) and the name in it that did not move; `None`: it was
    /// not about one of them.
    pub entry: Option<(&'static str, String)>,
    /// What the system said.
    pub error: io::Error,
}

impl From<io::Error> for Stuck {
    fn from(error: io::Error) -> Self {
        Self { entry: None, error }
    }
}

impl From<Errno> for Stuck {
    fn from(error: Errno) -> Self {
        io::Error::from(error).into()
    }
}

impl From<StateError> for Stuck {
    fn from(error: StateError) -> Self {
        match error {
            StateError::Io(kind) => io::Error::from(kind).into(),
            other => io::Error::other(other).into(),
        }
    }
}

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
pub fn out(root: &Path, place: &InPlace, uid: u32, step: Step<'_>) -> Result<usize, Stuck> {
    step();
    let home = home(root, uid)?;
    let mut moved = 0;
    for (dir, name) in place.pairs() {
        let to = home.join(name);
        private(&to)?;
        moved += move_all(name, (dir, &to), &home, step)?;
    }
    sync(&home)?;
    sync(root)?;
    Ok(moved)
}

/// Puts what lies in the own folder of the person `uid` in place (nothing for a person who was
/// never here).
pub fn into(root: &Path, place: &InPlace, uid: u32, step: Step<'_>) -> Result<usize, Stuck> {
    let home = home(root, uid)?;
    let mut moved = 0;
    for (dir, name) in place.pairs() {
        let from = home.join(name);
        match std::fs::symlink_metadata(&from) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
            Ok(_) => moved += move_all(name, (&from, dir), &home, step)?,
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
/// `folder`: what the two are called in a person's own folder.
fn move_all(
    folder: &'static str,
    (from, to): (&Path, &Path),
    home: &Path,
    step: Step<'_>,
) -> Result<usize, Stuck> {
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
            let stuck = |error: io::Error| Stuck {
                entry: Some((folder, name.to_string_lossy().into_owned())),
                error,
            };
            make_room(&dst, name, home, step).map_err(stuck)?;
            step();
            move_one(&by_name, (&src, &dst), name).map_err(stuck)?;
            moved += 1;
        }
    }
    Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty).into())
}

/// How a name goes from one folder to another (the tests put one in that refuses).
type Rename<'a> = &'a dyn Fn(&OwnedFd, &OwnedFd, &CStr) -> Result<(), Errno>;

fn by_name(src: &OwnedFd, dst: &OwnedFd, name: &CStr) -> Result<(), Errno> {
    renameat(src, name, dst, name)
}

/// Moves `name` from `src` to `dst`. When the kernel says that it is not of this file system
/// (`EXDEV`): a link, a socket or a pipe planted among the folders is nobody's and goes; from a
/// folder the sockets and pipes go, then it is tried once more. No app runs any more, and they
/// serve nobody else: a socket lies only in the memory of the Ultar kernel, which until
/// 25.12.2026 did not move a folder with one in it – the office app had left one behind, and
/// the second person could not sign in (G1).
fn move_one(rename: Rename<'_>, (src, dst): (&OwnedFd, &OwnedFd), name: &CStr) -> io::Result<()> {
    match rename(src, dst, name) {
        Err(Errno::XDEV) => {}
        done => return Ok(done?),
    }
    match kind_at(src, name) {
        Some(FileType::Symlink | FileType::Socket | FileType::Fifo) => {
            Ok(unlinkat(src, name, AtFlags::empty())?)
        }
        Some(FileType::Directory) => {
            let mut left = LOOKED;
            clear_nodes(src, name, 0, &mut left);
            Ok(rename(src, dst, name)?)
        }
        _ => Err(Errno::XDEV.into()),
    }
}

/// Removes the sockets and pipes in the folder `name` of `parent` and below it, as far as it
/// may; everything else stays, and no link is followed.
fn clear_nodes(parent: &OwnedFd, name: &CStr, depth: usize, left: &mut usize) {
    let flags = dir_flags() | OFlags::NOFOLLOW;
    let Ok(dir) = openat(parent, name, flags, Mode::empty()) else {
        return;
    };
    for entry in names(&dir).unwrap_or_default() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        match kind_at(&dir, &entry) {
            Some(FileType::Socket | FileType::Fifo) => {
                let _ = unlinkat(&dir, &entry, AtFlags::empty());
            }
            Some(FileType::Directory) if depth < DEPTH => {
                clear_nodes(&dir, &entry, depth + 1, left);
            }
            _ => {}
        }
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
