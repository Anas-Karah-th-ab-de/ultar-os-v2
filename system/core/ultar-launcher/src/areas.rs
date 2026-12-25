//! The user's file areas (`[permissions] files` of the manifest): which ones a
//! cell gets and where they live on the host.
//!
//! An area of a **system app** (profile `app.system`, signed with a system
//! key) is bound at `/areas/<name>` (`ULTAR_AREAS=/areas`), writable but never
//! executable when the manifest says `:rw`, read-only otherwise; the app gets
//! the user's files group (`areas_group`) as its only supplementary group, the
//! area directories are `2770` launcher:`areas_group` (what is made inside belongs to that group). Store apps get no area
//! yet (they need the user's choice per area – open point, ultar-launcher.md).
//! `app:data` is the app's own `/data`; `removable` comes from the volume
//! service; any other name is unknown and left out (default deny).

use rustix::fs::{AtFlags, FileType, Gid, Mode, OFlags};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

/// The areas the launcher knows (names below `/areas`).
pub const KNOWN: [&str; 8] = [
    "home",
    "documents",
    "downloads",
    "media-pictures",
    "media-music",
    "media-videos",
    "desktop",
    "trash",
];

/// The area of the drives (sticks, cards, the disks of other systems): not one of the person's
/// own folders but the folder the kernel mounts drives below (`[paths] drives_root`).
pub const DRIVES: &str = "removable";

/// Whether a manifest declares the drives area (`removable`, with or without `:rw`/`:ro`).
pub fn wants_drives(files: &[String]) -> bool {
    files.iter().any(|entry| {
        let base = entry.strip_suffix(":rw").or(entry.strip_suffix(":ro"));
        base.unwrap_or(entry) == DRIVES
    })
}

/// Whether a manifest declares the drives area writable (`removable:rw`).
pub fn drives_writable(files: &[String]) -> bool {
    files.iter().any(|entry| entry == "removable:rw")
}

/// The known areas a manifest declares: `(name, writable)`, each once.
pub fn declared(files: &[String]) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for entry in files {
        let (base, rw) = match entry.rsplit_once(':') {
            Some((base, "rw")) => (base, true),
            Some((base, "ro")) => (base, false),
            _ => (entry.as_str(), false),
        };
        let name = base.replace(':', "-");
        if !KNOWN.contains(&name.as_str()) {
            continue;
        }
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 |= rw,
            None => out.push((name, rw)),
        }
    }
    out
}

/// Host directory of area `name` below `root`.
pub fn host(root: &Path, name: &str) -> PathBuf {
    root.join(name)
}

/// Mode of an area and of the folders in it: the files group reads and writes, and what is made
/// inside belongs to that group too (set-group-id).
const SHARED_DIR: u32 = 0o2770;
/// Bits every file in an area needs so that each app with the area can work on it.
const SHARED_FILE: u32 = 0o660;
/// Most entries [`share`] looks at in one run, and the deepest folder.
const MAX_SHARED: usize = 200_000;
const MAX_DEPTH: usize = 32;

/// Makes the area directories (`2770`, group `group`) below `root`; an area
/// that cannot be made is left out (the app shows it as missing).
pub fn ensure(root: &Path, group: u32) {
    shared_dir(root, group);
    for name in KNOWN {
        shared_dir(&host(root, name), group);
    }
}

/// Makes the folder `dir` (`2770`, group `group`) that every app with the area works in.
pub(crate) fn shared_dir(dir: &Path, group: u32) {
    let _ = std::fs::create_dir_all(dir);
    // Group and mode go to the folder that was opened, never to what has its name a moment later:
    // apps write where some of these folders lie and may put a link in their place.
    if let Ok(fd) = rustix::fs::open(dir, DIR, Mode::empty()) {
        let _ = rustix::fs::fchown(&fd, None, Some(Gid::from_raw(group)));
        let _ = rustix::fs::fchmod(&fd, Mode::from_raw_mode(SHARED_DIR));
    }
}

/// Opens what is in the areas for the files group: until 23.12.2026 an app made its files `0600`
/// and its folders `0700` in a group of its own, so that a note the editor saved could not be
/// copied in Files or sent, printed, opened by any other app. Folders and regular files only,
/// opened one name at a time without following a link; a file with another name elsewhere (a hard
/// link) is left alone. Answers how many entries were changed.
pub fn share(root: &Path, group: u32) -> usize {
    let mut left = MAX_SHARED;
    let mut changed = 0;
    for name in KNOWN {
        let Ok(dir) = rustix::fs::open(host(root, name), DIR, Mode::empty()) else {
            continue;
        };
        share_dir(&dir, group, 0, &mut left, &mut changed);
    }
    changed
}

/// A folder, never through a link.
pub(crate) const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
/// (non-blocking: a pipe planted under the name must not hold the launcher)
const FILE: OFlags = OFlags::RDONLY
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn share_dir(dir: &OwnedFd, group: u32, depth: usize, left: &mut usize, changed: &mut usize) {
    let Ok(entries) = rustix::fs::Dir::read_from(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name == c"." || name == c".." {
            continue;
        }
        if *left == 0 {
            return;
        }
        *left -= 1;
        let Ok(stat) = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        let kind = FileType::from_raw_mode(stat.st_mode);
        let (flags, bits) = match kind {
            FileType::Directory => (DIR, SHARED_DIR),
            FileType::RegularFile if stat.st_nlink == 1 => (FILE, SHARED_FILE),
            _ => continue,
        };
        let right = stat.st_gid == group && stat.st_mode & bits == bits;
        if right && kind != FileType::Directory {
            continue;
        }
        let Ok(fd) = rustix::fs::openat(dir, name, flags, Mode::empty()) else {
            continue;
        };
        if !right && open_for_group(&fd, kind, group, bits) {
            *changed += 1;
        }
        if kind == FileType::Directory && depth < MAX_DEPTH {
            share_dir(&fd, group, depth + 1, left, changed);
        }
    }
}

/// The entry behind `fd` (still of `kind`) for `group`, its other bits as they are.
fn open_for_group(fd: &OwnedFd, kind: FileType, group: u32, bits: u32) -> bool {
    let Ok(stat) = rustix::fs::fstat(fd) else {
        return false;
    };
    if FileType::from_raw_mode(stat.st_mode) != kind {
        return false;
    }
    let mode = Mode::from_raw_mode(stat.st_mode & 0o777 | bits);
    rustix::fs::fchown(fd, None, Some(Gid::from_raw(group))).is_ok()
        && rustix::fs::fchmod(fd, mode).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The own group stands for the files group (a test runs without the right to use another).
    #[test]
    fn what_an_app_kept_to_itself_opens_for_the_files_group() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let root = std::env::temp_dir().join(format!("ultar-areas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let group = ultar_sys::gid();
        ensure(&root, group);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode(&root.join("documents")), 0o2770);
        let set = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let folder = root.join("documents/projekt");
        std::fs::create_dir(&folder).unwrap();
        let note = folder.join("notiz.txt");
        std::fs::write(&note, b"n").unwrap();
        set(&note, 0o600);
        set(&folder, 0o700);
        // a file outside, reached by a link and by a second name: both stay as they are
        let outside = root.join("draussen");
        std::fs::write(&outside, b"o").unwrap();
        set(&outside, 0o600);
        std::os::unix::fs::symlink(&outside, folder.join("verweis")).unwrap();
        std::fs::hard_link(&outside, folder.join("zweiter-name")).unwrap();
        assert_eq!(share(&root, group), 2);
        assert_eq!((mode(&folder), mode(&note)), (0o2770, 0o660));
        assert_eq!(std::fs::metadata(&note).unwrap().gid(), group);
        assert_eq!(mode(&outside), 0o600);
        assert_eq!(share(&root, group), 0, "a second run finds nothing to do");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// An app works where the folder lies and swaps it for a link again and again.
    #[test]
    fn a_link_put_in_its_place_meanwhile_opens_nothing_else() {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        use std::time::{Duration, Instant};
        let root = std::env::temp_dir().join(format!("ultar-areas-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let [dir, aside, other] = ["folder", "aside", "other"].map(|n| root.join(n));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir(&other).unwrap();
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mode = || std::fs::metadata(&other).unwrap().permissions().mode() & 0o7777;
        let over = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !over.load(Relaxed) {
                    let _ = std::fs::rename(&dir, &aside);
                    let _ = std::os::unix::fs::symlink(&other, &dir);
                    let _ = std::fs::remove_file(&dir);
                    let _ = std::fs::rename(&aside, &dir);
                }
            });
            let end = Instant::now() + Duration::from_secs(2);
            while Instant::now() < end && mode() == 0o700 {
                shared_dir(&dir, ultar_sys::gid());
            }
            over.store(true, Relaxed);
        });
        assert_eq!(mode(), 0o700, "the folder behind the link was opened");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_drives_area_is_asked_for_by_name() {
        let files = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(wants_drives(&files(&["home", "removable:rw"])));
        assert!(wants_drives(&files(&["removable"])));
        assert!(!wants_drives(&files(&[
            "home",
            "removable-x",
            "media:removable"
        ])));
        // it is not one of the person's own folders: `declared` leaves it out
        assert!(declared(&files(&["removable:rw"])).is_empty());
        // writable only when the manifest says so (OFFEN-PLAN 9.9d)
        assert!(drives_writable(&files(&["home", "removable:rw"])));
        assert!(!drives_writable(&files(&["removable"])));
        assert!(!drives_writable(&files(&["removable:ro"])));
    }

    #[test]
    fn only_known_areas_with_their_mode() {
        let files: Vec<String> = [
            "home:rw",
            "documents",
            "media:pictures:rw",
            "media:music:ro",
            "removable:rw",
            "app:data:rw",
            "../etc:rw",
            "documents:rw",
            "secret",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            declared(&files),
            vec![
                ("home".to_owned(), true),
                ("documents".to_owned(), true),
                ("media-pictures".to_owned(), true),
                ("media-music".to_owned(), false),
            ]
        );
        assert!(declared(&[]).is_empty());
    }
}
