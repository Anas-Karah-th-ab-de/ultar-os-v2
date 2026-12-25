//! What the launcher can free without anybody losing anything (`launcher.free_items`,
//! `launcher.free`).
//!
//! Only what the launcher made itself in its program tree and no longer needs:
//!
//! * [`FreeKind::Staging`] – a staging directory (`.new-<id>`) no installation is working
//!   on (installations and these calls exclude each other, `Launcher::programs`);
//! * [`FreeKind::OldVersion`] – the version before an update (`.old-<id>`), kept because
//!   the app ran, once no instance of the app runs and its current program is in place; and
//!   the version before kept to go back to (`.prev-<id>`, [`crate::previous`]) – freeing it
//!   means the app can no longer go back.
//!
//! Never an app's data, its program, or anything of the person. The cache folders of the
//! apps are listed and emptied by calls of their own ([`crate::caches`]); package files the
//! launcher does not keep (a package is read where the caller put it).
//!
//! An item is a kind and an app id, never a path: the id is checked like every app id and
//! the name below the program root is made here. The tree is opened folder by folder
//! without following a link and without leaving its file system; a link is removed, never
//! what it points to. Listing is bounded like `launcher.list` ([`crate::size`]), removing
//! by [`MAX_REMOVED`].

use crate::appid::AppId;
use crate::error::LaunchError;
use crate::launcher::{app_id, lock, Launcher};
use crate::programs;
use crate::size::{measure, Limits, Roots, LIST_TIME};
use rustix::fs::{fstat, open, openat, statat, unlinkat, AtFlags, Dir, FileType, Mode, OFlags};
use std::ffi::{CStr, CString};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::time::Instant;
use ultar_bus::messages::launcher::{
    FreeItem, FreeItemsReply, FreeKind, FreeRef, FreeReply, MAX_FREE_ITEMS,
};
use ultar_service::log::{Level, Record};

/// Most entries of the program root one `launcher.free_items` looks at.
const MAX_LOOKED: usize = 16_384;
/// Most entries one `launcher.free` removes (an unpacked payload holds at most 8192).
pub const MAX_REMOVED: usize = 100_000;
/// Deepest folder below an item that is entered.
const MAX_DEPTH: usize = 64;

fn dir_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
}

fn c_name(name: &str) -> Option<CString> {
    CString::new(name).ok()
}

/// Whether `name` in `dir` is a real directory (no link) on the file system `device`.
fn is_own_dir(dir: &OwnedFd, name: &CStr, device: u64) -> bool {
    statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).is_ok_and(|stat| {
        FileType::from_raw_mode(stat.st_mode) == FileType::Directory && stat.st_dev == device
    })
}

/// The program root (or an app's data directory), opened as what it must be: a real directory.
pub(crate) struct Root {
    fd: OwnedFd,
    device: u64,
}

impl Root {
    pub(crate) fn open(path: &Path) -> Option<Self> {
        let fd = open(path, dir_flags(), Mode::empty()).ok()?;
        let device = fstat(&fd).ok()?.st_dev;
        Some(Self { fd, device })
    }

    /// Whether `name` lies in it as a real directory of the same file system.
    pub(crate) fn holds_dir(&self, name: &str) -> bool {
        c_name(name).is_some_and(|name| is_own_dir(&self.fd, &name, self.device))
    }

    /// What lies in the root under a name of a leftover with a valid app id.
    fn leftovers(&self) -> Vec<(FreeKind, AppId)> {
        let Ok(entries) = Dir::read_from(&self.fd) else {
            return Vec::new();
        };
        entries
            .take(MAX_LOOKED)
            .flatten()
            .filter_map(|entry| programs::leftover_of(entry.file_name().to_str().ok()?))
            .collect()
    }

    /// Whether the item is there as a directory of its own and nothing needs it: an old
    /// version only when the app does not run (`live`) and its program is in place.
    fn may_go(&self, kind: FreeKind, id: &AppId, live: bool) -> bool {
        programs::leftover_names(kind, id)
            .iter()
            .any(|name| self.may_go_name(kind, id, name, live))
    }

    /// Whether the directory `name` (one of [`programs::leftover_names`] of the item) is there
    /// and nothing needs it.
    fn may_go_name(&self, kind: FreeKind, id: &AppId, name: &str, live: bool) -> bool {
        let needed = kind == FreeKind::OldVersion && (live || !self.holds_dir(id.as_str()));
        !needed && self.holds_dir(name)
    }
}

/// Removes trees and counts what went.
pub(crate) struct Removal {
    device: u64,
    left: usize,
    bytes: u64,
    /// Only files last written before then go (seconds since 1970).
    before: Option<u64>,
}

impl Removal {
    /// Removes on the file system of `root`, at most `left` entries.
    pub(crate) fn within(root: &Root, left: usize) -> Self {
        Self {
            device: root.device,
            left,
            bytes: 0,
            before: None,
        }
    }

    /// Leaves every file that was written at `cutoff` or later (seconds since 1970) where it
    /// is, and the folders that hold one.
    pub(crate) fn written_before(self, cutoff: u64) -> Self {
        let before = Some(cutoff);
        Self { before, ..self }
    }

    /// Removes the directory `name` of `root` with everything in it; `true`: it is gone.
    pub(crate) fn named(&mut self, root: &Root, name: &str) -> bool {
        c_name(name).is_some_and(|name| self.tree(&root.fd, &name, 0))
    }

    /// Removes the entry `name` of `root`, whatever it is; `true`: it is gone.
    pub(crate) fn any(&mut self, root: &Root, name: &str) -> bool {
        c_name(name).is_some_and(|name| self.entry(&root.fd, &name, 0))
    }

    /// The bytes of the files removed so far.
    pub(crate) const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// Removes the directory `name` in `parent` with everything in it; `true`: it is gone.
    /// A folder on another file system, or one that became a link, is not entered.
    fn tree(&mut self, parent: &OwnedFd, name: &CStr, depth: usize) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        let Ok(fd) = openat(parent, name, dir_flags(), Mode::empty()) else {
            return false;
        };
        if fstat(&fd).map_or(true, |stat| stat.st_dev != self.device) {
            return false;
        }
        let Ok(entries) = Dir::read_from(&fd) else {
            return false;
        };
        let names: Vec<CString> = entries
            .flatten()
            .map(|entry| entry.file_name().to_owned())
            .filter(|name| !matches!(name.to_bytes(), b"." | b".."))
            .take(self.left.saturating_add(1))
            .collect();
        let mut whole = true;
        for entry in &names {
            whole &= self.entry(&fd, entry, depth);
        }
        whole && unlinkat(parent, name, AtFlags::REMOVEDIR).is_ok()
    }

    /// Removes one entry of `dir`: a folder with its content, anything else by its name.
    fn entry(&mut self, dir: &OwnedFd, name: &CStr, depth: usize) -> bool {
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        let Ok(stat) = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            return false;
        };
        let kind = FileType::from_raw_mode(stat.st_mode);
        if kind == FileType::Directory {
            return self.tree(dir, name, depth + 1);
        }
        let written = crate::clean::here_since(stat.st_mtime, stat.st_ctime);
        if self.before.is_some_and(|cutoff| written >= cutoff) {
            return false;
        }
        let gone = unlinkat(dir, name, AtFlags::empty()).is_ok();
        if gone && kind == FileType::RegularFile {
            let length = u64::try_from(stat.st_size).unwrap_or(0);
            self.bytes = self.bytes.saturating_add(length);
        }
        gone
    }
}

impl Launcher {
    /// What could be freed now, with the bytes of each item, and how much is free where
    /// the programs are kept.
    pub fn free_items(&self) -> FreeItemsReply {
        let _programs = lock(&self.programs);
        let config = lock(&self.core).config.clone();
        let reserve = config.install_reserve;
        let Some(path) = &config.paths.apps.programs_root else {
            return FreeItemsReply {
                reserve,
                ..FreeItemsReply::default()
            };
        };
        let found: Vec<(FreeKind, AppId)> = Root::open(path).map_or_else(Vec::new, |root| {
            let found = root.leftovers();
            let core = lock(&self.core);
            found
                .into_iter()
                .filter(|(kind, id)| root.may_go(*kind, id, core.live(id)))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .take(MAX_FREE_ITEMS)
                .collect()
        });
        let deadline = Instant::now() + LIST_TIME;
        let items = found.into_iter().map(|(kind, id)| {
            // an old version may be there twice: held by a run (`.old-`) and kept to go back
            // to (`.prev-`); the item is both
            let mut bytes = Some(0u64);
            for name in programs::leftover_names(kind, &id) {
                let program = path.join(name);
                if !program.exists() {
                    continue;
                }
                let roots = Roots {
                    program,
                    data: Vec::new(),
                };
                let in_time = Instant::now() < deadline;
                let measured = in_time.then(|| measure(&roots, Limits::APP)).flatten();
                bytes = bytes.zip(measured).map(|(a, b)| a.saturating_add(b));
            }
            FreeItem {
                kind,
                app: id.to_string(),
                bytes,
            }
        });
        FreeItemsReply {
            items: items.collect(),
            available: crate::space::available(path),
            reserve,
        }
    }

    /// Frees exactly the items `named`; one that is not there, or needed again, is passed
    /// over. Too many items or an invalid app id frees nothing.
    pub fn free(&self, named: &[FreeRef]) -> Result<FreeReply, LaunchError> {
        if named.len() > MAX_FREE_ITEMS {
            return Err(LaunchError::Invalid);
        }
        let named: Vec<(FreeKind, AppId)> = named
            .iter()
            .map(|item| app_id(&item.app).map(|id| (item.kind, id)))
            .collect::<Result<_, _>>()?;
        let _programs = lock(&self.programs);
        let path = lock(&self.core).config.paths.apps.programs_root.clone();
        let Some(root) = path.as_deref().and_then(Root::open) else {
            return Ok(FreeReply::default());
        };
        let mut removal = Removal::within(&root, MAX_REMOVED);
        let mut removed = 0u32;
        for (kind, id) in &named {
            let live = lock(&self.core).live(id);
            let mut gone = false;
            for name in programs::leftover_names(*kind, id) {
                gone |= root.may_go_name(*kind, id, &name, live) && removal.named(&root, &name);
            }
            removed += u32::from(gone);
        }
        self.logger.emit(
            Record::new(Level::Info, "launcher.freed")
                .count("items", u64::from(removed))
                .count("bytes", removal.bytes),
        );
        Ok(FreeReply {
            freed: removal.bytes,
            removed,
        })
    }
}
