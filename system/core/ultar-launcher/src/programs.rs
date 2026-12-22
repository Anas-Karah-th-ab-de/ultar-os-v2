//! The programs of installed apps: where a package's payload lives.
//!
//! `launcher.install` unpacks the **verified** payload of a package into
//! `<programs_root>/<id>` – the launcher's own tree, never `/` – and the app's cell sees that
//! directory read-only at [`IN_CELL`]. A manifest names such a program as `/app/<path>`.
//!
//! * the payload is unpacked into a staging directory first (`.new-<id>`); only directories
//!   and regular files with relative paths get in, bounded in number and size
//!   ([`ultar_pkg::unpack_app_payload`]);
//! * the swap is two moves; the version before stays (`.old-<id>`) until the launcher's
//!   state is written, and comes back when that fails. A move is a rename; where the kernel
//!   only moves a directory with entries on its disk file system (`EXDEV` elsewhere, e.g. a
//!   memory file system), the tree is copied and the source removed;
//! * an app that runs while it is updated keeps the version it was started from: its cell
//!   holds that directory, so it is only renamed (never copied away) and stays as
//!   `.old-<id>` until the app's last instance ended ([`Staged::while_running`],
//!   [`drop_old`]). Where the directory cannot be renamed, or a version before is still in
//!   use, the update is refused as busy – a running app never loses its files;
//! * names starting with a dot are never app ids ([`crate::appid::AppId`]), so the staging
//!   names cannot collide with an app;
//! * after an update the version before is kept as `.prev-<id>` – at once, or when the last
//!   instance that held it ended – so the person can go back to it (`launcher.rollback`,
//!   [`crate::previous`], OFFEN-PLAN 2.13); one per app, replaced by the next update, freed
//!   like an old version ([`crate::free`]) and removed with the app;
//! * what an interrupted installation left behind is put right at start ([`recover`]).

use crate::appid::AppId;
use crate::datadir;
use crate::error::PackageError;
use crate::manifest::Manifest;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::FreeKind;
use ultar_pkg::{PayloadError, PayloadLimits};

/// Where an app's program directory appears in its cell.
pub const IN_CELL: &str = "/app";
const NEW: &str = ".new-";
const OLD: &str = ".old-";
const PREV: &str = ".prev-";

/// The name below the program root of what `kind` names for `id` ([`crate::free`]).
pub(crate) fn leftover_name(kind: FreeKind, id: &AppId) -> String {
    match kind {
        FreeKind::Staging => format!("{NEW}{id}"),
        FreeKind::OldVersion => format!("{OLD}{id}"),
    }
}

/// Every name below the program root that the item `kind` of `id` is: an old version may be
/// held by a run (`.old-`) and kept to go back to (`.prev-`).
pub(crate) fn leftover_names(kind: FreeKind, id: &AppId) -> Vec<String> {
    match kind {
        FreeKind::Staging => vec![leftover_name(kind, id)],
        FreeKind::OldVersion => vec![leftover_name(kind, id), format!("{PREV}{id}")],
    }
}

/// What the entry `name` of the program root is, if it is a leftover of a valid app id.
pub(crate) fn leftover_of(name: &str) -> Option<(FreeKind, AppId)> {
    let (kind, id) = if let Some(id) = name.strip_prefix(NEW) {
        (FreeKind::Staging, id)
    } else if let Some(id) = name.strip_prefix(OLD) {
        (FreeKind::OldVersion, id)
    } else {
        (FreeKind::OldVersion, name.strip_prefix(PREV)?)
    };
    AppId::new(id).ok().map(|id| (kind, id))
}

/// The kept version before the last update of `id` below `root` (it need not exist).
pub fn previous_dir(root: &Path, id: &AppId) -> PathBuf {
    root.join(format!("{PREV}{id}"))
}

/// The program directory of `id` below `root` (it need not exist).
pub fn dir(root: &Path, id: &AppId) -> PathBuf {
    root.join(id.as_str())
}

/// The part of `exec` below [`IN_CELL`], if it names a program of the package.
pub fn in_package(exec: &str) -> Option<&str> {
    exec.strip_prefix(IN_CELL)?
        .strip_prefix('/')
        .filter(|rest| !rest.is_empty())
}

/// `exec` as the host sees it: a program of the package lies in `app_dir`, anything else is
/// a path of the system (apps that run without a cell, where the operator accepted that).
pub fn on_host(exec: &str, app_dir: Option<&Path>) -> String {
    match (in_package(exec), app_dir) {
        (Some(rest), Some(dir)) => dir.join(rest).to_string_lossy().into_owned(),
        _ => exec.to_owned(),
    }
}

/// A payload unpacked next to its final place, not yet the app's program.
#[derive(Debug)]
pub struct Staged {
    staging: PathBuf,
    place: PathBuf,
    old: PathBuf,
    /// An instance of the app runs from the directory in place.
    live: bool,
}

/// The program directory after the swap, with the one before kept until [`Swapped::keep`].
#[derive(Debug)]
pub struct Swapped {
    place: PathBuf,
    old: PathBuf,
    had_old: bool,
    live: bool,
}

fn remove_tree(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

/// Copies a program tree (directories and regular files, as [`ultar_pkg::unpack_app_payload`]
/// leaves them) with its modes.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let mode = std::fs::symlink_metadata(from)?.permissions().mode() & 0o755;
    std::fs::create_dir(to)?;
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(mode))?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let meta = std::fs::symlink_metadata(&source)?;
        if meta.file_type().is_dir() {
            copy_tree(&source, &target)?;
        } else if meta.file_type().is_file() {
            let mut input = std::fs::File::open(&source)?;
            let mut output = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)?;
            std::io::copy(&mut input, &mut output)?;
            output.sync_all()?;
            let mode = meta.permissions().mode() & 0o755;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode))?;
        } else {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    Ok(())
}

/// Moves the directory `from` to the free name `to`: a rename, or – where the kernel does not
/// move a directory with entries (`EXDEV`) – a copy and the removal of the source.
fn move_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            if let Err(e) = copy_tree(from, to) {
                remove_tree(to);
                return Err(e);
            }
            std::fs::remove_dir_all(from)
        }
        other => other,
    }
}

/// Unpacks `payload` (verified by the caller) for `id` below `root`.
pub fn stage(root: &Path, id: &AppId, payload: &[u8]) -> Result<Staged, PackageError> {
    stage_with(root, id, |dest| {
        ultar_pkg::unpack_app_payload(payload, dest, PayloadLimits::APP)
    })
}

/// Lets `unpack` fill the staging directory of `id` below `root` (a verified payload, from
/// memory or straight from its file). The directory is the launcher's alone (`0700`) until
/// `unpack` said that all of it is good; if it fails, nothing stays.
pub fn stage_with(
    root: &Path,
    id: &AppId,
    unpack: impl FnOnce(&Path) -> Result<(), PayloadError>,
) -> Result<Staged, PackageError> {
    datadir::ensure_public_dir(root).map_err(|_| PackageError::Payload)?;
    let staged = Staged {
        staging: root.join(format!("{NEW}{id}")),
        place: dir(root, id),
        old: root.join(format!("{OLD}{id}")),
        live: false,
    };
    let mode = |bits| std::fs::set_permissions(&staged.staging, Permissions::from_mode(bits));
    remove_tree(&staged.staging);
    if let Err(e) = std::fs::create_dir(&staged.staging).and_then(|()| mode(0o700)) {
        staged.discard();
        return Err(crate::space::refusal(e.kind()));
    }
    // a device that ran full is its own answer; in every case nothing of the payload stays
    match unpack(&staged.staging)
        .map_err(|e| match e {
            PayloadError::NoSpace => PackageError::NoSpace,
            _ => PackageError::Payload,
        })
        .and_then(|()| mode(0o755).map_err(|e| crate::space::refusal(e.kind())))
    {
        Ok(()) => Ok(staged),
        Err(error) => {
            staged.discard();
            Err(error)
        }
    }
}

impl Staged {
    /// Whether the payload holds the regular, executable file `rel`.
    fn has_program(&self, rel: &str) -> bool {
        std::fs::symlink_metadata(self.staging.join(rel))
            .is_ok_and(|m| m.file_type().is_file() && m.permissions().mode() & 0o111 != 0)
    }

    /// Removes the staging directory: the installation was refused.
    pub fn discard(self) {
        remove_tree(&self.staging);
    }

    /// The app runs right now: the directory in place is in use and must stay whole.
    #[must_use]
    pub fn while_running(mut self) -> Self {
        self.live = true;
        self
    }

    /// Moves the directory in place aside. For a running app only a rename will do (its
    /// cell keeps the renamed directory), and not while a version before is still held.
    fn set_aside(&self) -> std::io::Result<()> {
        if !self.live {
            remove_tree(&self.old);
            return move_dir(&self.place, &self.old);
        }
        if self.old.exists() {
            return Err(std::io::ErrorKind::ResourceBusy.into());
        }
        std::fs::rename(&self.place, &self.old).map_err(|e| match e.kind() {
            std::io::ErrorKind::CrossesDevices => std::io::ErrorKind::ResourceBusy.into(),
            _ => e,
        })
    }

    /// Makes the staged payload the app's program directory. For a running app
    /// ([`Self::while_running`]) the error kind `ResourceBusy` means: not now.
    pub fn swap(self) -> std::io::Result<Swapped> {
        let had_old = match self.set_aside() {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => {
                remove_tree(&self.staging);
                return Err(e);
            }
        };
        if let Err(e) = move_dir(&self.staging, &self.place) {
            if had_old {
                let _ = move_dir(&self.old, &self.place);
            }
            remove_tree(&self.staging);
            return Err(e);
        }
        Ok(Swapped {
            place: self.place,
            old: self.old,
            had_old,
            live: self.live,
        })
    }
}

impl Swapped {
    /// Whether a version was in place before (an update, not a first installation).
    pub fn replaced(&self) -> bool {
        self.had_old
    }

    /// The installation is recorded: the directory before goes – unless the app runs from
    /// it; then it goes when the app ended ([`drop_old`]).
    pub fn keep(self) {
        if !self.live {
            remove_tree(&self.old);
        }
    }

    /// The update is recorded: the directory before becomes the version to go back to,
    /// with `kept` (its manifest and record, [`crate::previous`]) – at once, or, where the
    /// app runs from it, when the app ended ([`drop_old`]). Without `kept` like [`Self::keep`].
    pub fn keep_previous(self, kept: Option<&crate::previous::Kept>) {
        let Some(kept) = kept.filter(|_| self.had_old) else {
            return self.keep();
        };
        let root = self.place.parent().unwrap_or(Path::new("/"));
        let id = self
            .place
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        match AppId::new(id) {
            Ok(id) if self.live => crate::previous::announce(root, &id, kept),
            Ok(id) => crate::previous::keep(root, &id, kept, &self.old),
            Err(_) => remove_tree(&self.old),
        }
    }

    /// The installation could not be recorded: the directory before comes back.
    pub fn undo(self) {
        remove_tree(&self.place);
        if self.had_old {
            let _ = move_dir(&self.old, &self.place);
        }
    }
}

/// Whether every program the manifest names below [`IN_CELL`] is in the staged payload
/// (`None`: nothing was unpacked – then no program of a package can be named).
pub fn programs_present(manifest: &Manifest, staged: Option<&Staged>) -> bool {
    let service = manifest.service.as_ref().map(|(program, ..)| program);
    std::iter::once(&manifest.ui)
        .chain(service)
        .filter_map(|program| in_package(&program.exec))
        .all(|rel| staged.is_some_and(|s| s.has_program(rel)))
}

/// The version before of `id` that a running instance held (its last one ended) becomes the
/// version to go back to, where its update announced it ([`crate::previous::announce`]);
/// otherwise it goes.
pub fn drop_old(root: &Path, id: &AppId) {
    let old = root.join(format!("{OLD}{id}"));
    if old.exists() {
        crate::previous::attach(root, id, &old);
    }
}

/// Removes the program directory of `id` and the version kept before it (uninstall).
pub fn remove(root: &Path, id: &AppId) {
    remove_tree(&dir(root, id));
    remove_tree(&previous_dir(root, id));
}

/// The program tree `tree` (the kept version before, [`crate::previous`]) as a staged payload
/// of `id`, for going back to it (`launcher.rollback`): it is moved to the staging name, so
/// the swap and the recovery after an interruption are those of an installation.
pub(crate) fn stage_tree(root: &Path, id: &AppId, tree: &Path) -> std::io::Result<Staged> {
    let staged = Staged {
        staging: root.join(format!("{NEW}{id}")),
        place: dir(root, id),
        old: root.join(format!("{OLD}{id}")),
        live: false,
    };
    remove_tree(&staged.staging);
    std::fs::rename(tree, &staged.staging)?;
    Ok(staged)
}

/// Puts right what an interrupted installation left below `root`: where the swap did not
/// finish (the staging directory is still there, or nothing took the program's place) the
/// directory that was moved away comes back; where it finished, the directory moved away
/// becomes the version to go back to if its update announced it ([`crate::previous`]); every
/// other leftover goes.
pub fn recover(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    for id in names.iter().filter_map(|name| name.strip_prefix(OLD)) {
        let (old, place) = (root.join(format!("{OLD}{id}")), root.join(id));
        let unfinished = root.join(format!("{NEW}{id}")).exists() || !place.exists();
        if AppId::new(id).is_ok() && unfinished {
            remove_tree(&place);
            let _ = move_dir(&old, &place);
        } else if let Ok(id) = AppId::new(id) {
            crate::previous::attach(root, &id, &old);
        }
        remove_tree(&old);
    }
    for name in names.iter().filter(|name| name.starts_with(NEW)) {
        remove_tree(&root.join(name));
    }
    crate::previous::recover(root, &names);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> AppId {
        AppId::new(text).unwrap()
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ulaunch-programs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A payload with one executable `bin/tool` holding `text`.
    fn payload(text: &str) -> Vec<u8> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let src = scratch(&format!("src{n}"));
        std::fs::create_dir_all(src.join("bin")).unwrap();
        std::fs::write(src.join("bin/tool"), text).unwrap();
        std::fs::set_permissions(src.join("bin/tool"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
        let packed = ultar_pkg::pack_payload(&src).unwrap();
        std::fs::remove_dir_all(&src).unwrap();
        packed
    }

    #[test]
    fn leftovers_are_named_by_kind_and_app_and_read_back() {
        let app = id("acme.game");
        for kind in FreeKind::ALL {
            let name = leftover_name(kind, &app);
            assert_eq!(leftover_of(&name), Some((kind, app.clone())), "{name}");
        }
        assert_eq!(leftover_name(FreeKind::Staging, &app), ".new-acme.game");
        assert_eq!(leftover_name(FreeKind::OldVersion, &app), ".old-acme.game");
        for name in [
            "acme.game",
            ".new-",
            ".old-..",
            ".new-a/b",
            ".tmp-x",
            ".new-Bad",
        ] {
            assert_eq!(leftover_of(name), None, "{name}");
        }
    }

    #[test]
    fn package_paths_and_host_paths() {
        assert_eq!(in_package("/app/bin/tool"), Some("bin/tool"));
        assert_eq!(in_package("/app"), None);
        assert_eq!(in_package("/app/"), None);
        assert_eq!(in_package("/application/x"), None);
        assert_eq!(in_package("/usr/bin/tool"), None);
        let dir = Path::new("/p/camera");
        assert_eq!(on_host("/app/bin/tool", Some(dir)), "/p/camera/bin/tool");
        assert_eq!(on_host("/usr/bin/tool", Some(dir)), "/usr/bin/tool");
        assert_eq!(on_host("/app/bin/tool", None), "/app/bin/tool");
    }

    #[test]
    fn a_swap_replaces_the_program_and_an_undo_brings_the_old_one_back() {
        let root = scratch("swap");
        let app = id("acme.game");
        let first = stage(&root, &app, &payload("one")).unwrap();
        assert!(first.has_program("bin/tool"));
        assert!(!first.has_program("bin"));
        assert!(!first.has_program("bin/missing"));
        first.swap().unwrap().keep();
        let tool = dir(&root, &app).join("bin/tool");
        assert_eq!(std::fs::read_to_string(&tool).unwrap(), "one");
        // an update that cannot be recorded
        stage(&root, &app, &payload("two"))
            .unwrap()
            .swap()
            .unwrap()
            .undo();
        assert_eq!(std::fs::read_to_string(&tool).unwrap(), "one");
        // an update that is recorded
        stage(&root, &app, &payload("two"))
            .unwrap()
            .swap()
            .unwrap()
            .keep();
        assert_eq!(std::fs::read_to_string(&tool).unwrap(), "two");
        // a first installation that cannot be recorded leaves nothing
        let other = id("acme.other");
        stage(&root, &other, &payload("x"))
            .unwrap()
            .swap()
            .unwrap()
            .undo();
        assert!(!dir(&root, &other).exists());
        remove(&root, &app);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_tree_is_copied_with_its_modes_where_it_cannot_be_renamed() {
        let root = scratch("copy");
        let app = id("camera");
        stage(&root, &app, &payload("one"))
            .unwrap()
            .swap()
            .unwrap()
            .keep();
        let copy = root.join("copy");
        copy_tree(&dir(&root, &app), &copy).unwrap();
        let mode = |p: &str| {
            std::fs::metadata(copy.join(p))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777
        };
        assert_eq!(
            std::fs::read_to_string(copy.join("bin/tool")).unwrap(),
            "one"
        );
        assert_eq!((mode("bin"), mode("bin/tool")), (0o755, 0o755));
        // a target that exists is not overwritten
        assert!(copy_tree(&dir(&root, &app), &copy).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_refused_payload_leaves_nothing() {
        let root = scratch("refused");
        assert_eq!(
            stage(&root, &id("camera"), b"not an archive").unwrap_err(),
            PackageError::Payload
        );
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_payload_the_device_has_no_room_for_leaves_nothing_and_says_so() {
        let root = scratch("full");
        let full = stage_with(&root, &id("camera"), |dest| {
            // what the unpacker leaves when the device runs full half-way
            std::fs::create_dir(dest.join("bin")).unwrap();
            std::fs::write(dest.join("bin/half"), "ha").unwrap();
            Err(PayloadError::NoSpace)
        });
        assert_eq!(full.unwrap_err(), PackageError::NoSpace);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        let other = stage_with(&root, &id("camera"), |_| Err(PayloadError::Io));
        assert_eq!(other.unwrap_err(), PackageError::Payload);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn leftovers_of_an_interrupted_installation_are_put_right() {
        let root = scratch("recover");
        std::fs::create_dir_all(root.join(".new-camera/bin")).unwrap();
        // moved away, successor never arrived: comes back
        std::fs::create_dir_all(root.join(".old-files")).unwrap();
        std::fs::write(root.join(".old-files/mark"), "old").unwrap();
        // moved away and replaced: goes
        std::fs::create_dir_all(root.join(".old-editor")).unwrap();
        std::fs::create_dir_all(root.join("editor")).unwrap();
        // moved away, the successor only half in place (its staging is still there): comes back
        std::fs::create_dir_all(root.join(".old-sheet")).unwrap();
        std::fs::write(root.join(".old-sheet/mark"), "old").unwrap();
        std::fs::create_dir_all(root.join(".new-sheet")).unwrap();
        std::fs::create_dir_all(root.join("sheet/half")).unwrap();
        recover(&root);
        let mut names: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["editor", "files", "sheet"]);
        assert!(root.join("files/mark").is_file());
        assert!(root.join("sheet/mark").is_file() && !root.join("sheet/half").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
