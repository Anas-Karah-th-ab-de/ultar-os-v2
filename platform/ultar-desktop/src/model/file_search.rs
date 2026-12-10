//! The files source of the search (`search.source.files`, DESKTOP-SPEC §5.1 "Suche"): the
//! names of the files in the person's file areas (`<areas>/<area>`: home, documents,
//! downloads, pictures, music, videos, desktop – never the trash, never a drive). The shell
//! reads them the way it reads the desktop folder (`desk_files`): with the person's files
//! group (`userfiles`, rootfs `ids.toml`), names only – no file is opened, no link is
//! followed, hidden names and names that are not UTF-8 are left out. One walk is bounded in
//! names, entries looked at, depth and time ([`Budget`]) and runs beside the shell's loop
//! (`app/desktop/file_scan.rs`), never in it; the search only filters the names kept in
//! memory. A hit opens with its default app: its `files://<area>/…` URI goes to the
//! launcher (`launcher.resolve`, then `launcher.start`).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The person's areas that are searched, in this order (the launcher's names below the
/// areas root, `ultar-launcher` `areas::KNOWN` without the trash).
pub const AREAS: [&str; 7] = [
    "home",
    "documents",
    "downloads",
    "media-pictures",
    "media-music",
    "media-videos",
    "desktop",
];

/// How much one walk may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// Most file names kept.
    pub names: usize,
    /// Most folder entries looked at.
    pub looked: usize,
    /// Deepest folder below an area that is read (0: only the area itself).
    pub depth: usize,
    /// Longest the walk may take.
    pub time: Duration,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            names: 5000,
            looked: 20_000,
            depth: 8,
            time: Duration::from_millis(500),
        }
    }
}

/// One file found in an area.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FoundFile {
    /// Its area (one of [`AREAS`]).
    pub area: &'static str,
    /// The folders between the area and the file, in order (empty: directly in the area).
    pub folders: Vec<String>,
    /// Its name.
    pub name: String,
}

impl FoundFile {
    /// Its `files://` URI (Files' form: each part percent-encoded).
    pub fn uri(&self) -> String {
        let mut uri = format!("files://{}/", self.area);
        for part in &self.folders {
            uri.push_str(&super::desk_files::encode(part));
            uri.push('/');
        }
        uri.push_str(&super::desk_files::encode(&self.name));
        uri
    }

    /// The catalog key of its area's name (`desk.search.area.<short name>`).
    pub fn area_key(&self) -> String {
        let short = self.area.strip_prefix("media-").unwrap_or(self.area);
        format!("desk.search.area.{short}")
    }
}

/// The names of one walk; what the search looks through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileIndex {
    /// The files found: the shallower first, at each depth area by area, each folder in name
    /// order.
    pub files: Vec<FoundFile>,
    /// The walk reached its end within its budget (else: the first part of the areas).
    pub complete: bool,
    /// When the walk ended (ms of the shell's clock); `None`: never walked.
    pub read_at: Option<u64>,
}

/// A folder still to read: its area, the folders on the way, its path, its depth.
type Pending = (&'static str, Vec<String>, PathBuf, usize);

/// Walks the areas below `root` within `budget`: breadth first over all areas, so that what
/// lies near the top of every area is kept when the budget ends early.
pub fn walk(root: &Path, budget: Budget) -> FileIndex {
    let started = Instant::now();
    let mut index = FileIndex::default();
    let mut queue: VecDeque<Pending> = AREAS
        .iter()
        .map(|area| (*area, Vec::new(), root.join(area), 0))
        .filter(|(_, _, dir, _)| is_plain_dir(dir))
        .collect();
    let mut looked = 0usize;
    while let Some((area, folders, dir, depth)) = queue.pop_front() {
        let Some(entries) = read_folder(&dir, &mut looked, budget, started) else {
            return index;
        };
        for (name, folder) in entries {
            if folder {
                if depth < budget.depth {
                    let mut way = folders.clone();
                    way.push(name.clone());
                    queue.push_back((area, way, dir.join(&name), depth + 1));
                }
                continue;
            }
            if index.files.len() >= budget.names {
                return index;
            }
            index.files.push(FoundFile {
                area,
                folders: folders.clone(),
                name,
            });
        }
    }
    index.complete = true;
    index
}

/// A folder of its own (a link planted in its place is not followed).
fn is_plain_dir(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
}

/// The shown entries of `dir` in name order: `(name, is a folder)`. An unreadable folder has
/// none. `None` when the budget of entries or time ends while reading.
fn read_folder(
    dir: &Path,
    looked: &mut usize,
    budget: Budget,
    started: Instant,
) -> Option<Vec<(String, bool)>> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Some(Vec::new());
    };
    let mut out = Vec::new();
    for entry in entries {
        *looked += 1;
        if *looked > budget.looked || started.elapsed() > budget.time {
            return None;
        }
        let Ok(entry) = entry else { continue };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // the type of the entry itself: a link is neither a folder nor a file here
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') || name.chars().any(char::is_control) {
            continue;
        }
        if kind.is_dir() || kind.is_file() {
            out.push((name, kind.is_dir()));
        }
    }
    out.sort();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn areas(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("desk-find-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("documents/Projekte/2026")).unwrap();
        std::fs::create_dir_all(root.join("trash")).unwrap();
        std::fs::create_dir_all(root.join("media-pictures")).unwrap();
        for (path, body) in [
            ("documents/Bericht 2026.pdf", "x"),
            ("documents/Projekte/عقد.docx", "x"),
            ("documents/Projekte/2026/plan.xlsx", "x"),
            ("documents/.geheim.txt", "x"),
            ("media-pictures/Urlaub.png", "x"),
            ("trash/Bericht alt.pdf", "x"),
        ] {
            std::fs::write(root.join(path), body).unwrap();
        }
        root
    }

    fn names(index: &FileIndex) -> Vec<String> {
        index.files.iter().map(|f| f.name.clone()).collect()
    }

    #[test]
    fn the_areas_are_walked_without_the_trash_hidden_names_and_links() {
        let root = areas("walk");
        std::os::unix::fs::symlink("/etc", root.join("documents/etc")).unwrap();
        std::os::unix::fs::symlink("/etc/hostname", root.join("documents/name")).unwrap();
        let index = walk(&root, Budget::default());
        assert!(index.complete);
        assert_eq!(
            names(&index),
            ["Bericht 2026.pdf", "Urlaub.png", "عقد.docx", "plan.xlsx"],
            "the shallower first, at each depth area by area; no trash, no hidden name, no link"
        );
        let contract = &index.files[2];
        assert_eq!(contract.folders, ["Projekte"]);
        assert_eq!(contract.uri(), "files://documents/Projekte/عقد.docx");
        assert_eq!(index.files[0].uri(), "files://documents/Bericht%202026.pdf");
        assert_eq!(index.files[1].area_key(), "desk.search.area.pictures");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_walk_keeps_to_its_budget() {
        let root = areas("budget");
        let few = Budget {
            names: 2,
            ..Budget::default()
        };
        let index = walk(&root, few);
        assert!(!index.complete);
        assert_eq!(names(&index), ["Bericht 2026.pdf", "Urlaub.png"]);
        let shallow = Budget {
            depth: 1,
            ..Budget::default()
        };
        assert!(!names(&walk(&root, shallow)).contains(&"plan.xlsx".to_owned()));
        let no_time = Budget {
            time: Duration::ZERO,
            ..Budget::default()
        };
        assert!(walk(&root, no_time).files.is_empty());
        let little = Budget {
            looked: 3,
            ..Budget::default()
        };
        assert!(!walk(&root, little).complete);
        // an area that is a link is not walked; a missing root has nothing
        let _ = std::fs::remove_dir_all(root.join("media-pictures"));
        std::os::unix::fs::symlink(root.join("documents"), root.join("media-pictures")).unwrap();
        assert_eq!(walk(&root, Budget::default()).files.len(), 3);
        assert!(walk(&root.join("nowhere"), Budget::default())
            .files
            .is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
