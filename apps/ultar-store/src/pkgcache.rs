//! The Store's own downloaded package files (`<data>/catalog-cache/*.uap`, `*.part`).
//!
//! The online source loads a package next to its cached catalogue before the launcher
//! installs it. This module tidies exactly that folder and nothing else:
//!
//! * after a successful installation the package file goes ([`remove_installed`]);
//! * at the start of the Store, files left behind for more than a day go ([`sweep`]);
//! * "not enough space" offers what lies there as one line of its own ([`listed`],
//!   [`clear`]) – without the package of the installation that waits for the space.
//!
//! Only regular files directly in the folder with the ending `.uap` or `.part` are ever
//! touched: no link is followed or removed, no sub-folder is entered, the cached catalogue
//! stays. One pass looks at no more than [`MAX_ENTRIES`] names and takes no longer than
//! [`MAX_TIME`]; what it did not reach stays for the next one.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The folder inside the Store's data area ([`crate::data_dir`]).
pub const CACHE_DIR: &str = "catalog-cache";
/// The id of the Store's line in the list of what can be freed
/// (`store.free.item.store-packages` names it).
pub const ENTRY_ID: &str = "store-packages";
/// A file nobody touched for this long was left behind.
pub const ORPHAN_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Most names one pass looks at.
pub const MAX_ENTRIES: usize = 4096;
/// Longest time one pass takes.
pub const MAX_TIME: Duration = Duration::from_secs(2);

/// The Store's package folder, when it has a data area.
pub fn dir() -> Option<PathBuf> {
    crate::data_dir().map(|data| data.join(CACHE_DIR))
}

/// One of the Store's own files.
struct Own {
    path: PathBuf,
    bytes: u64,
    /// An unfinished download (`.part`).
    part: bool,
    modified: Option<SystemTime>,
}

impl Own {
    /// Untouched for longer than [`ORPHAN_AGE`]. A file without a readable time, or with
    /// one in the future, is not called old.
    fn orphaned(&self, now: SystemTime) -> bool {
        self.modified
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > ORPHAN_AGE)
    }
}

/// The package files directly in `dir`, within the bounds of one pass.
fn own_files(dir: &Path, started: Instant) -> Vec<Own> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.take(MAX_ENTRIES).flatten() {
        if started.elapsed() > MAX_TIME {
            break;
        }
        let path = entry.path();
        let part = match path.extension().and_then(|e| e.to_str()) {
            Some("uap") => false,
            Some("part") => true,
            _ => continue,
        };
        // the entry itself, never what a link points to
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        out.push(Own {
            path,
            bytes: meta.len(),
            part,
            modified: meta.modified().ok(),
        });
    }
    out
}

/// What "not enough space" may free: every finished package except `keep` (the one the
/// waiting installation needs), and unfinished downloads only once they are left behind –
/// a fresh `.part` may be a download of the background service that still runs.
fn freeable(dir: &Path, keep: Option<&Path>, now: SystemTime, started: Instant) -> Vec<Own> {
    own_files(dir, started)
        .into_iter()
        .filter(|file| keep != Some(file.path.as_path()))
        .filter(|file| !file.part || file.orphaned(now))
        .collect()
}

/// Removes `files` within the time of one pass; answers the bytes that really went.
fn remove(files: Vec<Own>, started: Instant) -> u64 {
    let mut freed = 0u64;
    for file in files {
        if started.elapsed() > MAX_TIME {
            break;
        }
        if std::fs::remove_file(&file.path).is_ok() {
            freed = freed.saturating_add(file.bytes);
        }
    }
    freed
}

/// The bytes "not enough space" can free in `dir`; `None` when there is nothing.
pub fn listed(dir: &Path, keep: Option<&Path>, now: SystemTime) -> Option<u64> {
    let files = freeable(dir, keep, now, Instant::now());
    (!files.is_empty()).then(|| {
        files
            .iter()
            .fold(0u64, |sum, f| sum.saturating_add(f.bytes))
    })
}

/// Frees what [`listed`] offered; answers the bytes that went.
pub fn clear(dir: &Path, keep: Option<&Path>, now: SystemTime) -> u64 {
    let started = Instant::now();
    remove(freeable(dir, keep, now, started), started)
}

/// The start of the Store: removes package files and unfinished downloads nobody touched
/// for more than a day. Answers the bytes that went.
pub fn sweep(dir: &Path, now: SystemTime) -> u64 {
    let started = Instant::now();
    let mut old = own_files(dir, started);
    old.retain(|file| file.orphaned(now));
    remove(old, started)
}

/// After a successful installation: removes `package` when it is one of the Store's own
/// files in `dir`. A package from a stick or a folder of the person is never touched.
pub fn remove_installed(dir: &Path, package: &Path) -> bool {
    package.parent() == Some(dir)
        && own_files(dir, Instant::now())
            .iter()
            .any(|file| !file.part && file.path == package)
        && std::fs::remove_file(package).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(dir: &Path, name: &str, bytes: usize, age: Duration) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; bytes]).unwrap();
        let at = SystemTime::now() - age;
        let handle = std::fs::File::options().write(true).open(&path).unwrap();
        handle.set_modified(at).unwrap();
        path
    }

    const FRESH: Duration = Duration::from_secs(60);
    const OLD: Duration = Duration::from_secs(25 * 60 * 60);

    #[test]
    fn the_start_removes_only_package_files_left_behind_for_more_than_a_day() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let old_pkg = file(dir, "old.uap", 10, OLD);
        let old_part = file(dir, "broken.uap.part", 20, OLD);
        let fresh_pkg = file(dir, "fresh.uap", 40, FRESH);
        let fresh_part = file(dir, "running.uap.part", 80, FRESH);
        // the cached catalogue is old too – and not a package file
        let catalogue = file(dir, "ultar-catalog.toml", 5, OLD);
        assert_eq!(sweep(dir, SystemTime::now()), 30);
        assert!(!old_pkg.exists() && !old_part.exists());
        assert!(fresh_pkg.exists() && fresh_part.exists() && catalogue.exists());
        // a second start finds nothing
        assert_eq!(sweep(dir, SystemTime::now()), 0);
        assert_eq!(sweep(&dir.join("missing"), SystemTime::now()), 0);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_folders_are_neither_followed_nor_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("cache");
        std::fs::create_dir(&dir).unwrap();
        // a file and a folder of the person outside the Store's folder
        let outside = file(tmp.path(), "document.uap", 100, OLD);
        let folder = tmp.path().join("photos");
        std::fs::create_dir(&folder).unwrap();
        let photo = file(&folder, "photo.uap", 100, OLD);
        std::os::unix::fs::symlink(&outside, dir.join("link.uap")).unwrap();
        std::os::unix::fs::symlink(&folder, dir.join("folder.part")).unwrap();
        let sub = dir.join("sub.uap");
        std::fs::create_dir(&sub).unwrap();
        let inner = file(&sub, "inner.uap", 100, OLD);
        let now = SystemTime::now();
        assert_eq!(listed(&dir, None, now), None);
        assert_eq!(clear(&dir, None, now), 0);
        assert_eq!(sweep(&dir, now), 0);
        assert!(!remove_installed(&dir, &dir.join("link.uap")));
        assert!(outside.exists() && photo.exists() && inner.exists());
        assert!(dir.join("link.uap").symlink_metadata().is_ok());
        assert!(dir.join("folder.part").symlink_metadata().is_ok());
    }

    #[test]
    fn freeing_offers_packages_but_not_the_waiting_one_or_a_running_download() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let waiting = file(dir, "waiting.uap", 1000, FRESH);
        let other = file(dir, "other.uap", 300, FRESH);
        let running = file(dir, "running.uap.part", 50, FRESH);
        let broken = file(dir, "broken.uap.part", 7, OLD);
        let now = SystemTime::now();
        assert_eq!(listed(dir, Some(&waiting), now), Some(307));
        assert_eq!(clear(dir, Some(&waiting), now), 307);
        assert!(waiting.exists() && running.exists());
        assert!(!other.exists() && !broken.exists());
        assert_eq!(listed(dir, Some(&waiting), now), None);
        // without a waiting installation the package is offered too
        assert_eq!(listed(dir, None, now), Some(1000));
    }

    #[test]
    fn an_installed_package_goes_only_from_the_stores_own_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("cache");
        let stick = tmp.path().join("stick");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&stick).unwrap();
        let own = file(&dir, "media.uap", 10, FRESH);
        let foreign = file(&stick, "media.uap", 10, FRESH);
        let catalogue = file(&dir, "ultar-catalog.toml", 10, FRESH);
        assert!(!remove_installed(&dir, &foreign));
        assert!(!remove_installed(&dir, &catalogue));
        assert!(remove_installed(&dir, &own));
        assert!(foreign.exists() && catalogue.exists() && !own.exists());
        // already gone: nothing is claimed
        assert!(!remove_installed(&dir, &own));
    }

    #[test]
    fn one_pass_looks_at_a_bounded_number_of_names() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for n in 0..MAX_ENTRIES + 20 {
            std::fs::write(dir.join(format!("{n}.uap")), b"x").unwrap();
        }
        let seen = own_files(dir, Instant::now()).len();
        assert_eq!(seen, MAX_ENTRIES);
        // a pass that is out of time looks at nothing more
        let long_ago = Instant::now().checked_sub(MAX_TIME + Duration::from_secs(1));
        if let Some(started) = long_ago {
            assert!(own_files(dir, started).is_empty());
        }
    }
}
