//! Where the files are and where the backup may go: the person's areas in the app's cell and the
//! drives that can be written.

use crate::fault::Fault;
use crate::vault::{self, FOLDER};
use std::path::{Path, PathBuf};
use ultar_i18n::calendar::Date;

/// The areas that are backed up, in the order they are shown (the trash is not).
pub const AREAS: [&str; 7] = [
    "documents",
    "media-pictures",
    "media-videos",
    "media-music",
    "desktop",
    "downloads",
    "home",
];
/// The area the drives are in.
const DRIVES: &str = "removable";
/// Where what is brought back goes.
const BACK: &str = "documents";
/// The folder it is written to first: it gets its name when it is whole.
const PART: &str = ".ultar-backup.part";

/// A drive that can take the backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stick {
    /// Its folder.
    pub root: PathBuf,
    /// Free bytes.
    pub free: u64,
}

/// The areas of the person and the drives as the cell shows them.
#[derive(Clone, Debug)]
pub struct Places {
    /// The areas (`/areas`).
    pub areas: PathBuf,
    /// The drives, a folder each (`/areas/removable`).
    pub drives: PathBuf,
}

impl Places {
    /// The places below `areas`, the drives among them.
    pub fn new(areas: impl Into<PathBuf>) -> Places {
        let areas = areas.into();
        let drives = areas.join(DRIVES);
        Places { areas, drives }
    }

    /// The areas there are.
    pub fn areas(&self) -> Vec<&'static str> {
        let there = |a: &&str| self.areas.join(a).is_dir();
        AREAS.into_iter().filter(there).collect()
    }

    /// The folders of a run: every area but those left out.
    pub fn folders(&self, skipped: &[String]) -> Vec<PathBuf> {
        let wanted = |a: &&str| !skipped.iter().any(|l| l == a);
        let areas = self.areas().into_iter().filter(wanted);
        areas.map(|a| self.areas.join(a)).collect()
    }

    /// The drives that can be written, by name.
    pub fn sticks(&self) -> Vec<Stick> {
        let Ok(entries) = std::fs::read_dir(&self.drives) else {
            return Vec::new();
        };
        let roots = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir());
        let stick = |root: PathBuf| {
            let vfs = rustix::fs::statvfs(&root).ok()?;
            let read_only = vfs.f_flag.contains(rustix::fs::StatVfsMountFlags::RDONLY);
            let free = vfs.f_bavail.saturating_mul(vfs.f_frsize);
            (!read_only).then_some(Stick { root, free })
        };
        let mut sticks: Vec<Stick> = roots.filter_map(stick).collect();
        sticks.sort_by(|a, b| a.root.cmp(&b.root));
        sticks
    }

    /// The backup called `name` for a run on it; the log says why there is none.
    pub fn open(&self, name: &str) -> Result<PathBuf, Fault> {
        if let Some((dir, _)) = self.backup(name) {
            return Ok(dir);
        }
        let state = |root: PathBuf| match rustix::fs::statvfs(&root) {
            Err(e) => format!("{e}"),
            Ok(_) => match std::fs::metadata(root.join(FOLDER).join(name).join("config")) {
                Err(e) => format!("no backup, {e}"),
                Ok(_) => "there again, or read only".to_owned(),
            },
        };
        let drives: Vec<String> = match std::fs::read_dir(&self.drives) {
            Err(e) => vec![format!("the drives: {e}")],
            Ok(all) => all.flatten().map(|e| state(e.path())).collect(),
        };
        eprintln!("ultar-backup: not on a drive ({})", drives.join("; "));
        Err(Fault::Drive)
    }

    /// The backup called `name`, on whatever drive it is now, and that drive.
    pub fn backup(&self, name: &str) -> Option<(PathBuf, PathBuf)> {
        if name.is_empty() {
            return None;
        }
        let sticks = self.sticks().into_iter();
        let mut places = sticks.map(|s| (s.root.join(FOLDER).join(name), s.root));
        places.find(|(dir, _)| dir.join("config").is_file())
    }

    /// Every backup on the drives.
    pub fn backups(&self) -> Vec<PathBuf> {
        let sticks = self.sticks();
        sticks.iter().flat_map(|s| vault::found(&s.root)).collect()
    }

    /// The folder files are brought back to before they are whole. Only the one that holds the turn
    /// ([`crate::store::Store::turn`]) uses it; what an ended run left there goes first.
    pub fn part(&self) -> PathBuf {
        let part = self.areas.join(BACK).join(PART);
        let _ = std::fs::remove_dir_all(&part);
        part
    }

    /// A folder that is not there yet, below the documents, for what is brought back.
    pub fn back(&self, name: &str) -> PathBuf {
        let root = self.areas.join(BACK);
        let first = root.join(name);
        let more = (2..1000).map(|n| root.join(format!("{name} ({n})")));
        let mut all = std::iter::once(first.clone()).chain(more);
        all.find(|p| !p.exists()).unwrap_or(first)
    }
}

/// Day and time of a version as a part of a folder's name, the same in every language and in order.
pub fn stamp(unix: i64, zone: i32) -> String {
    let Ok(day) = Date::from_unix_seconds(unix, zone) else {
        return String::new();
    };
    let minute = (unix + i64::from(zone)).rem_euclid(86_400) / 60;
    let (h, m) = (minute / 60, minute % 60);
    let (year, month, day) = (day.year(), day.month(), day.day());
    format!("{year:04}-{month:02}-{day:02} {h:02}.{m:02}")
}

/// The area a folder of a version is, by its last part.
pub fn area_of(folder: &Path) -> Option<&'static str> {
    let name = folder.file_name()?.to_str()?;
    AREAS.into_iter().find(|a| *a == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_names_its_folder_by_the_persons_clock() {
        assert_eq!(stamp(1_798_156_800, 0), "2026-12-25 00.00");
        assert_eq!(stamp(1_798_156_800 - 60, 0), "2026-12-24 23.59");
        assert_eq!(stamp(1_798_156_800 - 60, 3 * 3600), "2026-12-25 02.59");
    }

    #[test]
    fn the_areas_that_are_there_and_a_new_folder_for_what_comes_back() {
        let dir = std::env::temp_dir().join(format!("ultar-backup-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for area in ["documents/alt", "home", "trash", "removable/STICK"] {
            std::fs::create_dir_all(dir.join(area)).unwrap();
        }
        let places = Places::new(&dir);
        assert_eq!(places.areas(), ["documents", "home"]);
        assert_eq!(
            places.folders(&["home".to_owned()]),
            [dir.join("documents")]
        );
        assert_eq!(places.back("neu"), dir.join("documents/neu"));
        assert_eq!(places.back("alt"), dir.join("documents/alt (2)"));
        std::fs::create_dir_all(places.part().join("halb")).unwrap();
        assert!(!places.part().exists(), "what an ended run left is gone");
        let sticks = places.sticks();
        assert_eq!(
            (sticks.len(), sticks[0].root.clone()),
            (1, dir.join("removable/STICK"))
        );
        assert_eq!(places.backup("a1"), None);
        let there = dir.join("removable/STICK/Ultar-Backup/a1");
        std::fs::create_dir_all(&there).unwrap();
        std::fs::write(there.join("config"), "x").unwrap();
        let found = places.backup("a1").unwrap();
        assert_eq!(found, (there.clone(), dir.join("removable/STICK")));
        assert_eq!((places.backups(), places.backup("")), (vec![there], None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
