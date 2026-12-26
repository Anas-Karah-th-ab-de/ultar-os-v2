//! Path resolution inside a view: every path of a process is resolved here, in view coordinates,
//! and only the result is translated to a host path.
//!
//! `..` is clamped at the view root and symbolic links are followed in view coordinates (an absolute
//! target restarts at the view root), so no input can name a host path outside the view.

use super::mount::{join, MountNs, Opts};
use super::{tmpfs, Isolation, ViewTag};
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;

/// Most symbolic links followed in one resolution.
pub const MAX_LINKS: u32 = 40;

/// Why a path could not be resolved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathError {
    /// Too many symbolic links (a loop).
    TooManyLinks,
    /// A directory descriptor from another view was used as the base.
    OtherView,
    /// `/proc/self/fd/N` as a directory of the path, and descriptor N is none.
    NotDir,
    /// The directory behind a descriptor was removed, or moved out of the view.
    Gone,
    /// A link that belongs to an app was met by somebody else (`links.rs`).
    OfAnApp,
}

impl PathError {
    /// Linux error number (negative): `ELOOP`, `EXDEV`, `ENOTDIR`, `ENOENT` or `EACCES`.
    pub fn errno(self) -> i64 {
        match self {
            PathError::TooManyLinks => -40,
            PathError::OtherView => -18,
            PathError::NotDir => -20,
            PathError::Gone => -2,
            PathError::OfAnApp => -13,
        }
    }
}

/// Snapshot of a group's file tree view, taken under the process lock and used without it.
pub struct View {
    mnt: Arc<MountNs>,
    root: String,
    confined: bool,
    tag: ViewTag,
    /// The effective user id of the process the view belongs to.
    user: u32,
}

/// A resolved path.
pub struct Loc {
    /// Path as the process sees it (absolute, normalised, links resolved).
    pub view: String,
    /// Path in the kernel's host tree.
    pub host: String,
    /// The covering mount is read-only, or the disk takes nothing (`fs_late::only_read`).
    pub read_only: bool,
    /// Nothing below the covering mount may be executed (`noexec`).
    pub no_exec: bool,
    /// The view is narrower than the host tree.
    pub confined: bool,
    /// Tag of the view the path was resolved in.
    pub tag: ViewTag,
    /// The path is a mount point of the view (removing or renaming it answers `EBUSY`).
    pub mount_point: bool,
}

impl Loc {
    /// What is forbidden there, for a descriptor that is opened through it.
    pub fn opts(&self) -> Opts {
        Opts { read_only: self.read_only, no_exec: self.no_exec }
    }
}

impl View {
    /// Snapshot the view of a group.
    pub fn of(iso: &Isolation) -> View {
        View { mnt: iso.mnt.clone(), root: iso.root.clone(), confined: iso.confined(), tag: iso.view_tag(), user: iso.cred.euid() }
    }

    /// Tag of this view.
    pub fn tag(&self) -> ViewTag {
        self.tag
    }

    /// Whether it is narrower than the host tree.
    pub fn confined(&self) -> bool {
        self.confined
    }

    /// The number of its mount namespace.
    pub fn ns(&self) -> u64 {
        self.mnt.id()
    }

    fn locate(&self, parts: &[String]) -> Loc {
        let mut view = String::from("/");
        view.push_str(&parts.join("/"));
        let t = self.mnt.translate(&join(&self.root, &view));
        // (a disk that takes nothing answers `EROFS` when a file is opened to write, not first when it is stored)
        let read_only = t.opts.read_only || crate::fs::fs_late::only_read(&t.host);
        Loc { view, host: t.host, read_only, no_exec: t.opts.no_exec, confined: self.confined, tag: self.tag, mount_point: t.mount_point }
    }

    /// The view path that shows the host path `host` (what `/proc/self/fd/N` reads in a cell), or
    /// `None` when this view does not reach it.
    pub fn view_of(&self, host: &str) -> Option<String> {
        self.mnt.paths_of(host).into_iter().find_map(|ns| {
            let rest = crate::isolation::mount::below(&ns, &self.root)?;
            let view = join("/", rest);
            (self.host_of(&view) == host).then_some(view)
        })
    }

    /// Host path of the absolute, already resolved view path `view_path`.
    pub fn host_of(&self, view_path: &str) -> String {
        self.mnt.translate(&join(&self.root, view_path)).host
    }

    /// Resolve `path` relative to the view directory `base`. With `follow_last` a symbolic link in the
    /// last component is followed too.
    pub fn walk(&self, base: &str, path: &str, follow_last: bool) -> Result<Loc, PathError> {
        if !self.confined {
            // the unconfined host view walks lexically (ext4 follows links inside itself); only a path that
            // does not exist that way is walked again with its links resolved here: a link into another
            // mount (`/etc/resolv.conf -> ../run/ultar/net/resolv.conf`) was "No such file" before
            // (G1 14.12.2026: no name resolution on the device)
            let lexical = self.walk_with(base, path, follow_last, false)?;
            if crate::fs::stat(&lexical.host).is_some() || tmpfs::stat(&lexical.host).is_some() {
                return Ok(lexical);
            }
            return self.walk_with(base, path, follow_last, true);
        }
        self.walk_with(base, path, follow_last, true)
    }

    /// The directory behind the entry at the components `parts` when that is `fd/N`, `cwd` or `root` of the
    /// calling process in `/proc`: links that lead to the directory itself, as Linux follows them, not to
    /// the text they read as. `None`: another entry, or a descriptor that is not open. A descriptor opened
    /// in another view is no way into it, as for a relative path (`openat`).
    fn behind(&self, parts: &[String]) -> Option<Result<String, PathError>> {
        let fd = matches!(parts, [.., fd, n] if fd == "fd" && n.bytes().all(|b| b.is_ascii_digit()));
        if !fd && !matches!(parts.last().map(String::as_str), Some("cwd" | "root")) {
            return None;
        }
        let host = self.locate(parts).host;
        let (_, entry) = crate::procfs::pid_entry(&host).filter(|e| e.0 == crate::proc::current_group())?;
        match entry {
            "root" => return Some(Ok(String::from("/"))),
            "cwd" => return crate::syscall::with(|p| Ok(p.g.cwd.clone())),
            _ => {}
        }
        let n = entry.strip_prefix("fd/")?.parse::<u64>().ok()?;
        crate::syscall::with(|p| {
            p.fd(n).map(|d| match &d.kind {
                crate::proc::FdKind::Dir(d) if d.tag == self.tag => d.place(self).map_err(|_| PathError::Gone),
                crate::proc::FdKind::Dir(_) => Err(PathError::OtherView),
                _ => Err(PathError::NotDir),
            })
        })
        .flatten()
    }

    /// [`Self::walk`] with links resolved here (`links_here`) or purely lexical.
    fn walk_with(&self, base: &str, path: &str, follow_last: bool, links_here: bool) -> Result<Loc, PathError> {
        let mut parts: Vec<String> = Vec::new();
        if !path.starts_with('/') {
            parts.extend(base.split('/').filter(|c| !c.is_empty()).map(String::from));
        }
        let mut todo: Vec<String> = path.split('/').rev().map(String::from).collect();
        let mut links = 0;
        while let Some(c) = todo.pop() {
            match c.as_str() {
                "" | "." => continue,
                ".." => {
                    parts.pop();
                    continue;
                }
                _ => parts.push(c),
            }
            let last = todo.iter().all(|c| c.is_empty() || c == ".");
            match self.behind(&parts) {
                Some(Ok(dir)) if !last || follow_last => {
                    parts = dir.split('/').filter(|c| !c.is_empty()).map(String::from).collect();
                    continue;
                }
                // (the entry itself, its last name in the path: the caller deals with it)
                Some(Err(e)) if !last => return Err(e),
                _ => {}
            }
            if !links_here {
                continue;
            }
            if last && !follow_last {
                break;
            }
            let here = self.locate(&parts);
            if let Some((target, owner)) = link_and_owner(&here) {
                if !super::links::followed(owner, self.user) {
                    return Err(PathError::OfAnApp);
                }
                links += 1;
                if links > MAX_LINKS {
                    return Err(PathError::TooManyLinks);
                }
                parts.pop();
                if target.starts_with('/') {
                    parts.clear();
                }
                todo.extend(target.split('/').rev().map(String::from));
            }
        }
        Ok(self.locate(&parts))
    }
}

/// Target of the symbolic link at a resolved location, without following it.
pub fn link_at(loc: &Loc) -> Option<String> {
    link_and_owner(loc).map(|(target, _)| target)
}

/// [`link_at`] and whose the link is, as far as that decides who follows it: one in the kernel's trees or in a
/// tmpfs, which only its cell sees, counts as root's.
fn link_and_owner(loc: &Loc) -> Option<(String, u32)> {
    // the device tree's `driver` links (`devices/sysfs.rs`)
    if loc.host.starts_with("/sys/bus/") || loc.host.starts_with("/sys/dev/") {
        return crate::devices::sysfs::link(&loc.host).map(|t| (t, 0));
    }
    if tmpfs::is_private(&loc.host) {
        return tmpfs::readlink(&loc.host).map(|t| (t, 0));
    }
    // Links on ext4 are followed here in every view: ext4 alone resolves a target only inside its own file
    // system, so a link into another mount (`/etc/resolv.conf -> ../run/ultar/net/resolv.conf`, the tmpfs of
    // the network service) was "No such file" on the host (G1 14.12.2026: no name resolution at all), and a
    // confined view must not leave absolute targets to ext4 either (it would resolve them against the disk's
    // root). Resolved against the view's root, as on Linux.
    crate::fs::disk_link(&loc.host).map(|(target, owner, _)| (target, owner))
}

/// Parent directory of an absolute normalised path.
pub fn parent(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => String::from("/"),
        Some(i) => path[..i].to_string(),
    }
}
