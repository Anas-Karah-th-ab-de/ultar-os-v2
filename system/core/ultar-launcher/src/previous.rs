//! The version before an update, kept so the person can go back to it (`launcher.rollback`),
//! and each app's history of versions (`launcher.history`) – OFFEN-PLAN 2.13.
//!
//! **What is kept.** After an update the launcher keeps, below its program root, one
//! container per app: `.prev-<id>/` (`0700`) with
//!
//! * `record` – `ultar-previous 1`, then `<version> <profile> <signer>` of the version before;
//! * `manifest.toml` – that version's verified manifest (as the launcher stored it);
//! * `program/` – its program directory, moved there from `.old-<id>`.
//!
//! Manifest, record and program are bound by living in one directory that only ever appears
//! complete: it is built as `.prevnew-<id>` and renamed into place. Where the app runs while
//! it is updated, the container is made without `program/` at the update ("announced") and
//! the directory the running instance held is moved in when the app ended
//! ([`crate::programs::drop_old`], at start also [`crate::programs::recover`]); a container
//! that never got its program goes at start. A second update replaces the container.
//!
//! **Going back.** Only to that kept version, only when the app does not run, and only when
//! its signer is the installed version's signer (the same full key identity) and is not
//! revoked now ([`crate::revoked`]); the kept manifest is parsed and admitted by its profile
//! again and must name the app's id and every program in `program/`. The app keeps its user
//! id, its data and – as far as the version before declares them – its grants. The version
//! that is replaced is not kept: it comes back as an ordinary update. This is the one way an
//! app's version goes down: never through `launcher.install` ([`crate::install::may_replace`]),
//! never to a package from outside, and – for the Store – only after an administrator
//! confirmed it in the system dialog ([`crate::confirm::Change::Rollback`], always asked).
//!
//! **Freeing.** The container is an "old version" for `launcher.free_items` / `free`
//! ([`crate::free`]); freed, the app cannot go back. Uninstalling removes it.
//!
//! **History.** `<state_dir>/history/<id>`: one line `<seconds> <kind> <version>` per
//! installation, update, rollback and removal, the last [`MAX_HISTORY`] kept.

use crate::appid::AppId;
use crate::confirm::Change;
use crate::error::{LaunchError, PackageError};
use crate::launcher::{app_id, lock, Launcher};
use crate::manifest::Manifest;
use crate::profile::ProfileName;
use crate::programs;
use crate::store::Entry;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::{
    HistoryEntry, HistoryKind, HistoryReply, RollbackReply, MAX_HISTORY,
};
use ultar_service::log::{Level, Record};

const RECORD: &str = "record";
const MANIFEST: &str = "manifest.toml";
const PROGRAM: &str = "program";
const MAGIC: &str = "ultar-previous 1";
const BUILDING: &str = ".prevnew-";
/// Largest record file.
const MAX_RECORD: u64 = 512;
/// Largest history file.
const MAX_HISTORY_BYTES: u64 = 16 * 1024;
/// Directory of the history files in the state directory.
const HISTORY_DIR: &str = "history";

/// The version before an update, as it is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// Its version.
    pub version: String,
    /// Its profile.
    pub profile: ProfileName,
    /// The full identity of the key that signed it.
    pub signer: String,
    /// Its verified manifest, as the launcher stored it.
    pub manifest: Vec<u8>,
}

impl Kept {
    /// The version before `previous` (an installed entry) with its stored manifest `bytes`.
    pub fn of(previous: &Entry, bytes: Vec<u8>) -> Self {
        Self {
            version: previous.version.clone(),
            profile: previous.profile,
            signer: previous.signer.clone(),
            manifest: bytes,
        }
    }

    fn record(&self) -> String {
        format!(
            "{MAGIC}\n{} {} {}\n",
            self.version,
            self.profile.word(),
            self.signer
        )
    }

    fn parse(record: &str, manifest: Vec<u8>) -> Option<Self> {
        let mut lines = record.lines();
        if lines.next()? != MAGIC {
            return None;
        }
        let words: Vec<&str> = lines.next()?.split(' ').collect();
        let [version, profile, signer] = words[..] else {
            return None;
        };
        let version_ok = !version.is_empty()
            && version.len() <= 32
            && version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b));
        let signer_ok = signer.len() == 64
            && signer
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !(version_ok && signer_ok && lines.next().is_none()) {
            return None;
        }
        Some(Self {
            version: version.to_owned(),
            profile: ProfileName::from_word(profile)?,
            signer: signer.to_owned(),
            manifest,
        })
    }
}

/// The installed entry `manifest` replaces and the version before to keep for going back to it
/// (2.13): an installed app of a package with programs, never an app of another system, never
/// the same version again.
pub(crate) fn kept_before(
    core: &crate::launcher::Core,
    manifest: &Manifest,
) -> (Option<Entry>, Option<Kept>) {
    let before = core
        .store
        .state
        .get(&manifest.id)
        .filter(|e| e.installed)
        .cloned();
    let kept = before
        .as_ref()
        .filter(|e| e.profile != ProfileName::Foreign && e.version != manifest.version)
        .and_then(|e| {
            let bytes = core.store.load_manifest(&manifest.id).ok()?;
            Some(Kept::of(e, bytes))
        });
    (before, kept)
}

fn remove_tree(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn building(root: &Path, id: &AppId) -> PathBuf {
    root.join(format!("{BUILDING}{id}"))
}

/// Writes a container for `kept` (without its program) at `at`.
fn write_container(at: &Path, kept: &Kept) -> std::io::Result<()> {
    remove_tree(at);
    std::fs::create_dir(at)?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700))?;
    crate::atomic::write(&at.join(RECORD), kept.record().as_bytes(), 0o600)?;
    crate::atomic::write(&at.join(MANIFEST), &kept.manifest, 0o600)
}

/// The update is recorded and `old` (the program directory before it) is no longer used:
/// it becomes the version to go back to, with `kept`. Where that fails nothing is kept and
/// `old` goes.
pub(crate) fn keep(root: &Path, id: &AppId, kept: &Kept, old: &Path) {
    let (tmp, prev) = (building(root, id), programs::previous_dir(root, id));
    let built = write_container(&tmp, kept).and_then(|()| std::fs::rename(old, tmp.join(PROGRAM)));
    remove_tree(&prev);
    if built.and_then(|()| std::fs::rename(&tmp, &prev)).is_err() {
        remove_tree(&tmp);
        remove_tree(old);
    }
}

/// The update of a running app is recorded: the container for `kept` is made now, its
/// program comes when the app ended ([`attach`]). The container kept until now goes.
pub(crate) fn announce(root: &Path, id: &AppId, kept: &Kept) {
    let (tmp, prev) = (building(root, id), programs::previous_dir(root, id));
    remove_tree(&prev);
    if write_container(&tmp, kept)
        .and_then(|()| std::fs::rename(&tmp, &prev))
        .is_err()
    {
        remove_tree(&tmp);
    }
}

/// `old` (the version a running instance held) is no longer used: it goes into the container
/// its update announced; without one (or one that has a program already) it goes.
pub(crate) fn attach(root: &Path, id: &AppId, old: &Path) {
    let prev = programs::previous_dir(root, id);
    let waiting = std::fs::symlink_metadata(prev.join(RECORD)).is_ok_and(|m| m.is_file())
        && std::fs::symlink_metadata(prev.join(PROGRAM)).is_err();
    if !waiting || std::fs::rename(old, prev.join(PROGRAM)).is_err() {
        remove_tree(old);
    }
}

/// At start, after the leftovers of installations were put right: containers that were being
/// built and containers that never got their program go.
pub(crate) fn recover(root: &Path, names: &[String]) {
    for name in names {
        if name.starts_with(BUILDING) {
            remove_tree(&root.join(name));
        } else if let Some(id) = name.strip_prefix(".prev-") {
            let prev = root.join(name);
            let whole = AppId::new(id).is_ok()
                && std::fs::symlink_metadata(prev.join(PROGRAM)).is_ok_and(|m| m.is_dir());
            if !whole {
                remove_tree(&prev);
            }
        }
    }
}

/// Removes what is kept of `id`.
pub fn remove(root: &Path, id: &AppId) {
    remove_tree(&programs::previous_dir(root, id));
}

/// The kept version before of `id` with its program directory, if a whole one is there.
pub fn load(root: &Path, id: &AppId) -> Option<(Kept, PathBuf)> {
    let prev = programs::previous_dir(root, id);
    if !std::fs::symlink_metadata(&prev).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let program = prev.join(PROGRAM);
    if !std::fs::symlink_metadata(&program).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let record = crate::atomic::read(&prev.join(RECORD), MAX_RECORD).ok()?;
    let manifest =
        crate::atomic::read(&prev.join(MANIFEST), crate::manifest::MAX_BYTES as u64).ok()?;
    Some((
        Kept::parse(std::str::from_utf8(&record).ok()?, manifest)?,
        program,
    ))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn history_file(state_dir: &Path, id: &AppId) -> PathBuf {
    state_dir.join(HISTORY_DIR).join(id.as_str())
}

/// The history of `id`, oldest first (lines that cannot be read are passed over).
pub fn history(state_dir: &Path, id: &AppId) -> Vec<HistoryEntry> {
    let Ok(bytes) = crate::atomic::read(&history_file(state_dir, id), MAX_HISTORY_BYTES) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let entries: Vec<HistoryEntry> = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let at = words.next()?.parse().ok()?;
            let kind = HistoryKind::from_word(words.next()?)?;
            let version = words.next()?;
            let ok = !version.is_empty()
                && version.len() <= 32
                && version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b));
            (ok && words.next().is_none()).then(|| HistoryEntry {
                at,
                kind,
                version: version.to_owned(),
            })
        })
        .collect();
    let skip = entries.len().saturating_sub(MAX_HISTORY);
    entries.into_iter().skip(skip).collect()
}

/// Adds a line to the history of `id` (best effort: a history that cannot be written changes
/// nothing else).
pub(crate) fn note(state_dir: &Path, id: &AppId, kind: HistoryKind, version: &str) {
    let mut entries = history(state_dir, id);
    entries.push(HistoryEntry {
        at: now(),
        kind,
        version: version.to_owned(),
    });
    let skip = entries.len().saturating_sub(MAX_HISTORY);
    let text: String = entries
        .iter()
        .skip(skip)
        .map(|e| format!("{} {} {}\n", e.at, e.kind.word(), e.version))
        .collect();
    let dir = state_dir.join(HISTORY_DIR);
    if crate::datadir::ensure_private_dir(&dir).is_ok() {
        let _ = crate::atomic::write(&history_file(state_dir, id), text.as_bytes(), 0o600);
    }
}

/// Whether the stored signer `installed` (full or a short id of an older state file) is the
/// full identity `kept`.
fn same_signer(installed: &str, kept: &str) -> bool {
    kept.len() == 64
        && (installed == kept || (installed.len() == 16 && kept.starts_with(installed)))
}

impl Launcher {
    /// `launcher.history`: what the launcher installed of `app` and what it could go back to.
    pub fn history(&self, app: &str) -> Result<HistoryReply, LaunchError> {
        let id = app_id(app)?;
        let config = lock(&self.core).config.clone();
        let entries = history(&config.paths.state_dir, &id);
        let rollback = self
            .rollback_target(&id)
            .ok()
            .map(|(kept, ..)| kept.version);
        if entries.is_empty() && lock(&self.core).store.state.get(&id).is_none() {
            return Err(LaunchError::UnknownApp);
        }
        Ok(HistoryReply { entries, rollback })
    }

    /// `launcher.rollback` for an administrator: goes back to the kept version before.
    pub fn rollback(&self, app: &str) -> Result<RollbackReply, LaunchError> {
        self.rollback_with(app, None)
    }

    /// Like [`Self::rollback`], but only when `ask` says yes (the Store's call): the question
    /// names the version it goes back to.
    pub fn rollback_asking(
        &self,
        app: &str,
        ask: &dyn Fn(&Change) -> bool,
    ) -> Result<RollbackReply, LaunchError> {
        self.rollback_with(app, Some(ask))
    }

    /// The kept version `id` could go back to now, its manifest and its program directory.
    fn rollback_target(&self, id: &AppId) -> Result<(Kept, Manifest, PathBuf), LaunchError> {
        let none = LaunchError::Package(PackageError::NoPrevious);
        let core = lock(&self.core);
        let installed = core.installed(id)?.clone();
        let root = core.config.paths.apps.programs_root.clone().ok_or(none)?;
        let config = core.config.clone();
        drop(core);
        let (kept, program) = load(&root, id).ok_or(none)?;
        if kept.profile != installed.profile
            || kept.profile == ProfileName::Foreign
            || !(same_signer(&installed.signer, &kept.signer)
                || crate::install::handed_over(&config, id, &kept.signer, &installed.signer))
            || kept.version == installed.version
        {
            return Err(none);
        }
        crate::revoked::may_start(&config, &kept.signer).map_err(LaunchError::Package)?;
        let manifest = Manifest::parse(&kept.manifest)
            .map_err(|e| LaunchError::Package(PackageError::Manifest(e)))?;
        if manifest.id != *id || manifest.version != kept.version {
            return Err(none);
        }
        kept.profile
            .profile()
            .admit(&manifest)
            .map_err(|e| LaunchError::Package(PackageError::Profile(e)))?;
        Ok((kept, manifest, program))
    }

    fn rollback_with(
        &self,
        app: &str,
        ask: Option<&dyn Fn(&Change) -> bool>,
    ) -> Result<RollbackReply, LaunchError> {
        let id = app_id(app)?;
        let (asked, ..) = self.rollback_target(&id)?;
        if let Some(ask) = ask {
            let change = Change::Rollback {
                app: self.named(app),
                version: asked.version.clone(),
            };
            if !ask(&change) {
                return Err(LaunchError::Declined);
            }
        }
        let _programs = lock(&self.programs);
        // looked at again under the lock: what is done is what was asked about
        let (kept, manifest, program) = self.rollback_target(&id)?;
        if kept != asked {
            return Err(LaunchError::Declined);
        }
        let core = lock(&self.core);
        if core.stopping {
            return Err(LaunchError::ShuttingDown);
        }
        if core.live(&id) || core.removing.contains(&id) {
            return Err(LaunchError::Busy);
        }
        let root = core
            .config
            .paths
            .apps
            .programs_root
            .clone()
            .ok_or(LaunchError::Package(PackageError::NoPrevious))?;
        let staged = programs::stage_tree(&root, &id, &program)
            .map_err(|_| LaunchError::Package(PackageError::NoPrevious))?;
        self.swap_back(core, &root, &id, (kept, manifest), staged)
    }

    /// The kept version `staged` takes the app's place and is recorded; on any failure the
    /// installed version stays.
    fn swap_back(
        &self,
        mut core: std::sync::MutexGuard<'_, crate::launcher::Core>,
        root: &Path,
        id: &AppId,
        (kept, manifest): (Kept, Manifest),
        staged: programs::Staged,
    ) -> Result<RollbackReply, LaunchError> {
        let (root, id) = (root.to_path_buf(), id.clone());
        if !programs::programs_present(&manifest, Some(&staged)) {
            staged.discard();
            remove(&root, &id);
            return Err(LaunchError::Package(PackageError::Program));
        }
        let swapped = staged.swap().map_err(|e| match e.kind() {
            std::io::ErrorKind::ResourceBusy => LaunchError::Busy,
            kind => LaunchError::Storage(crate::store::StateError::Io(kind)),
        })?;
        let current = core.installed(&id)?.clone();
        let before = core.store.load_manifest(&id).ok();
        let recorded = Self::record_rollback(&mut core, &id, &manifest, &kept, &current);
        core.sizes.forget(&id);
        match recorded {
            Ok(()) => {
                swapped.keep();
                remove(&root, &id);
                note(
                    &core.config.paths.state_dir,
                    &id,
                    HistoryKind::RolledBack,
                    &kept.version,
                );
                drop(core);
                self.logger.emit(
                    Record::new(Level::Info, "launcher.rolled_back")
                        .id_or_invalid("app", id.as_str()),
                );
                Ok(RollbackReply {
                    app: id.to_string(),
                    version: kept.version,
                })
            }
            Err(error) => {
                swapped.undo();
                // the entry and the manifest of the version that stays
                if let Some(bytes) = before {
                    let _ = core.store.save_manifest(&id, &bytes);
                }
                core.store.state.put(id.clone(), current);
                let _ = core.store.save();
                let _ = core.write_rights_or_withdraw();
                Err(error)
            }
        }
    }

    fn record_rollback(
        core: &mut crate::launcher::Core,
        id: &AppId,
        manifest: &Manifest,
        kept: &Kept,
        current: &Entry,
    ) -> Result<(), LaunchError> {
        let granted = crate::install::granted_after(manifest, kept.profile, Some(current.clone()));
        let digest = core.store.save_manifest(id, &kept.manifest)?;
        core.store.state.put(
            id.clone(),
            Entry {
                uid: current.uid,
                profile: kept.profile,
                installed: true,
                version: kept.version.clone(),
                digest,
                granted,
                signer: kept.signer.clone(),
            },
        );
        core.store.save()?;
        core.write_rights_or_withdraw()
    }
}

#[cfg(test)]
#[path = "previous_tests.rs"]
mod tests;
