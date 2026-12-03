//! Where the dialog may look: the sub-folders of the granted areas (`$ULTAR_AREAS`, in the
//! cell `/areas`) and what lies below them. Nothing else is shown or handed out.
//!
//! Rules, all checked here:
//! - a place is a root (a real sub-folder of the areas) and a list of plain names below it;
//!   a name is never `.` or `..` and never holds `/`, NUL or a control character;
//! - a symbolic link is neither shown nor entered (`symlink_metadata` on every step from the
//!   root down); hidden entries (leading dot) are not shown;
//! - at most [`MAX_ENTRIES`] entries of a folder are read.
//!
//! The checks are made on paths, one step after another. Between a check and the caller's
//! own use of the path a folder can still be swapped: then the cell's mounts are the boundary.

use crate::name::{check_name, has_ending, is_plain_name, is_shown_name};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// Where the cell binds the granted areas when `ULTAR_AREAS` is not set.
pub const DEFAULT_AREAS: &str = "/areas";
/// Most entries read from one folder.
pub const MAX_ENTRIES: usize = 5000;
/// Deepest folder below a root the dialog goes to.
pub const MAX_DEPTH: usize = 64;

/// Areas in the order they are offered; others follow by name.
const ORDER: [&str; 9] = [
    "documents",
    "downloads",
    "desktop",
    "home",
    "media-pictures",
    "media-music",
    "media-videos",
    "share",
    "removable",
];
/// The trash is no place to open from or save to.
const NEVER: &str = "trash";

/// Why a folder cannot be shown or a path not be handed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    /// The folder is not there (any more).
    Gone,
    /// Reading is not allowed.
    Permission,
    /// A symbolic link is on the way.
    Link,
    /// The place is not below a root.
    Outside,
    /// Anything else the system reported.
    Other,
}

impl FsError {
    /// i18n key of the message.
    pub fn key(self) -> &'static str {
        match self {
            FsError::Gone => "office-pick.error.gone",
            FsError::Permission => "office-pick.error.permission",
            FsError::Link => "office-pick.error.link",
            FsError::Outside => "office-pick.error.outside",
            FsError::Other => "office-pick.error.read",
        }
    }

    /// i18n key of what to do about it.
    pub fn hint_key(self) -> &'static str {
        match self {
            FsError::Gone => "office-pick.hint.gone",
            FsError::Permission => "office-pick.hint.permission",
            FsError::Link | FsError::Outside => "office-pick.hint.link",
            FsError::Other => "office-pick.hint.retry",
        }
    }

    fn of(e: &std::io::Error) -> FsError {
        match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => FsError::Gone,
            ErrorKind::PermissionDenied => FsError::Permission,
            _ => FsError::Other,
        }
    }
}

/// Which entries of a folder are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only folders (a folder is asked for).
    pub folders_only: bool,
    /// Endings of the files shown, lower case, without the dot; empty: every file.
    pub endings: Vec<String>,
}

impl Filter {
    /// `true` when the file called `name` is shown.
    pub fn takes_file(&self, name: &str) -> bool {
        !self.folders_only
            && (self.endings.is_empty() || self.endings.iter().any(|e| has_ending(name, e)))
    }
}

/// A folder or a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A real folder.
    Folder,
    /// A regular file.
    File,
}

/// One shown entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: Kind,
}

/// The shown entries of a folder: folders first, each group by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// The entries.
    pub entries: Vec<Entry>,
    /// The folder has more than [`MAX_ENTRIES`] entries: the rest was not read.
    pub truncated: bool,
    /// Files that are there but not of the kind asked for.
    pub filtered: usize,
}

/// A place: a root and the names below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loc {
    /// Index of the root in [`Roots::all`].
    pub root: usize,
    /// Names from the root down (each one [`is_plain_name`]).
    pub parts: Vec<String>,
}

impl Loc {
    /// The root itself.
    pub fn root(root: usize) -> Loc {
        Loc {
            root,
            parts: Vec::new(),
        }
    }

    /// The entry called `name` in this folder; `None` for a name that is no plain name or a
    /// place too deep.
    pub fn child(&self, name: &str) -> Option<Loc> {
        if !is_plain_name(name) || self.parts.len() >= MAX_DEPTH {
            return None;
        }
        let mut loc = self.clone();
        loc.parts.push(name.to_owned());
        Some(loc)
    }

    /// The folder this one is in; `None` at a root.
    pub fn parent(&self) -> Option<Loc> {
        let mut loc = self.clone();
        loc.parts.pop().map(|_| loc)
    }
}

/// What has the name a file is to be saved under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Nothing: the name is free.
    Free,
    /// A regular file (it would be replaced).
    File,
    /// A folder.
    Folder,
    /// A link or something else that is no file.
    Other,
}

/// A root: one granted area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    /// Name of the area's folder (`documents`, `downloads` …).
    pub name: String,
    /// Its absolute path.
    pub path: PathBuf,
}

/// The roots of the dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roots {
    roots: Vec<Root>,
}

impl Roots {
    /// The real sub-folders of `areas` (an absolute path); links, hidden folders and the
    /// trash are left out. Nothing readable there: no roots.
    pub fn open(areas: &Path) -> Roots {
        let mut roots = Vec::new();
        let plain = areas.is_absolute()
            && areas
                .components()
                .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
        let Some(base) = areas.to_str().filter(|_| plain) else {
            return Roots { roots };
        };
        let Ok(dir) = std::fs::read_dir(base) else {
            return Roots { roots };
        };
        for entry in dir.take(MAX_ENTRIES).flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let real_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if real_dir && is_shown_name(&name) && name != NEVER {
                let path = Path::new(base).join(&name);
                roots.push(Root { name, path });
            }
        }
        let rank = |r: &Root| {
            ORDER
                .iter()
                .position(|o| *o == r.name)
                .unwrap_or(ORDER.len())
        };
        roots.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
        Roots { roots }
    }

    /// The roots in the order they are offered.
    pub fn all(&self) -> &[Root] {
        &self.roots
    }

    /// The path of `loc`, built from the root's path and the names; `None` for a root that
    /// is not there or a name that is no plain name.
    pub fn path(&self, loc: &Loc) -> Option<PathBuf> {
        let root = self.roots.get(loc.root)?;
        if loc.parts.len() > MAX_DEPTH || !loc.parts.iter().all(|p| is_plain_name(p)) {
            return None;
        }
        let mut path = root.path.clone();
        path.extend(&loc.parts);
        Some(path)
    }

    /// The place `path` names, by its spelling alone: absolute, below a root, every step a
    /// plain name (no `.`, no `..`). Whether it exists is not looked at.
    pub fn locate(&self, path: &Path) -> Option<Loc> {
        if !path.is_absolute() {
            return None;
        }
        self.roots.iter().enumerate().find_map(|(i, root)| {
            let rest = path.strip_prefix(&root.path).ok()?;
            let mut loc = Loc::root(i);
            for part in rest.components() {
                let Component::Normal(name) = part else {
                    return None;
                };
                loc = loc.child(name.to_str()?)?;
            }
            // `strip_prefix` and `components` drop `.` steps: only the exact spelling counts
            (self.path(&loc)?.as_os_str() == path.as_os_str().to_str()?.trim_end_matches('/'))
                .then_some(loc)
        })
    }

    /// Walks from the root down to the folder `loc` and returns its path: every step is a
    /// real folder, none a symbolic link.
    pub fn folder(&self, loc: &Loc) -> Result<PathBuf, FsError> {
        let root = self.roots.get(loc.root).ok_or(FsError::Outside)?;
        self.path(loc).ok_or(FsError::Outside)?;
        let mut path = root.path.clone();
        real_folder(&path)?;
        for part in &loc.parts {
            path.push(part);
            real_folder(&path)?;
        }
        Ok(path)
    }

    /// Where the dialog starts: the folder `wanted` if it is a real folder below a root,
    /// else the nearest folder above it that is, else (a place outside) the first root.
    /// `None` without roots.
    pub fn start(&self, wanted: Option<&Path>) -> Option<Loc> {
        let mut at = wanted.and_then(|p| self.locate(p));
        while let Some(loc) = at {
            if self.folder(&loc).is_ok() {
                return Some(loc);
            }
            at = loc.parent();
        }
        (!self.roots.is_empty()).then(|| Loc::root(0))
    }

    /// The shown entries of the folder `loc` (see the module's rules).
    pub fn list(&self, loc: &Loc, filter: &Filter) -> Result<Listing, FsError> {
        let path = self.folder(loc)?;
        let mut dir = std::fs::read_dir(&path).map_err(|e| FsError::of(&e))?;
        let mut listing = Listing::default();
        for (read, entry) in dir.by_ref().enumerate() {
            if read == MAX_ENTRIES {
                listing.truncated = true;
                break;
            }
            let entry = entry.map_err(|e| FsError::of(&e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            // the entry's own type: a link is a link here, whatever it points to
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if !is_shown_name(&name) {
                continue;
            }
            if kind.is_dir() {
                listing.entries.push(Entry {
                    name,
                    kind: Kind::Folder,
                });
            } else if kind.is_file() {
                if filter.takes_file(&name) {
                    listing.entries.push(Entry {
                        name,
                        kind: Kind::File,
                    });
                } else if !filter.folders_only {
                    listing.filtered += 1;
                }
            }
        }
        listing.entries.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then_with(|| ultar_i18n::collation::compare(&a.name, &b.name))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(listing)
    }

    /// What has the name `name` in the folder `loc`.
    pub fn probe(&self, loc: &Loc, name: &str) -> Result<Probe, FsError> {
        let folder = self.folder(loc)?;
        if !is_plain_name(name) {
            return Err(FsError::Outside);
        }
        match std::fs::symlink_metadata(folder.join(name)) {
            Ok(m) if m.file_type().is_file() => Ok(Probe::File),
            Ok(m) if m.file_type().is_dir() => Ok(Probe::Folder),
            Ok(_) => Ok(Probe::Other),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Probe::Free),
            Err(e) => Err(FsError::of(&e)),
        }
    }

    /// The path of the existing file or folder `loc` (`kind` says which), checked once more
    /// before it is handed out: below a root, no link on the way, and itself a real file or
    /// folder.
    pub fn existing(&self, loc: &Loc, kind: Kind) -> Result<PathBuf, FsError> {
        let found = match (loc.parent(), loc.parts.last()) {
            (Some(parent), Some(name)) => self.probe(&parent, name)?,
            _ => self.folder(loc).map(|_| Probe::Folder)?,
        };
        match (found, kind) {
            (Probe::File, Kind::File) | (Probe::Folder, Kind::Folder) => {
                self.path(loc).ok_or(FsError::Outside)
            }
            (Probe::Free, _) => Err(FsError::Gone),
            _ => Err(FsError::Link),
        }
    }

    /// The path a file called `name` is saved under in the folder `loc`, checked once more
    /// before it is handed out: the folder is real, the name may be saved under, and what is
    /// there now is a regular file or nothing.
    pub fn target(&self, loc: &Loc, name: &str) -> Result<PathBuf, FsError> {
        if check_name(name) != Ok(name) {
            return Err(FsError::Outside);
        }
        match self.probe(loc, name)? {
            Probe::Free | Probe::File => Ok(self.folder(loc)?.join(name)),
            Probe::Folder | Probe::Other => Err(FsError::Link),
        }
    }
}

/// `path` is a folder and not a symbolic link.
fn real_folder(path: &Path) -> Result<(), FsError> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| FsError::of(&e))?;
    let kind = meta.file_type();
    if kind.is_symlink() {
        Err(FsError::Link)
    } else if kind.is_dir() {
        Ok(())
    } else {
        Err(FsError::Gone)
    }
}
