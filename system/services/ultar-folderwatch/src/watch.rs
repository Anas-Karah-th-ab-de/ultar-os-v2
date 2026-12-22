//! What is watched, and what is new: no bus here.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use ultar_bus::messages::folder_watch::{is_id, ID_LEN, MAX_WATCHED};

/// Most names read from one folder per look; beyond that the folder counts as unchanged
/// (a folder that large is not watched name by name).
pub const MAX_NAMES: usize = 20_000;

/// The watched folders, by id (what is kept on disk).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Id → path.
    pub folders: BTreeMap<String, PathBuf>,
}

/// The watched folders with the names seen last.
#[derive(Debug, Default)]
pub struct Watches {
    kept: Kept,
    /// Id → the names at the last look (`None`: not looked at yet – the first look only notes).
    seen: BTreeMap<String, Option<BTreeSet<String>>>,
}

/// `path` when it is a folder that may be watched: absolute, without `.`/`..`, below `root`
/// (not `root` itself), and the folder and every folder between `root` and it is a real folder,
/// not a link.
pub fn allowed(path: &str, root: &Path) -> Option<PathBuf> {
    // the text itself, part by part: `Path` would pass over a `.` in the middle
    let plain_text = path.starts_with('/')
        && path
            .split('/')
            .skip(1)
            .all(|part| !part.is_empty() && part != "." && part != "..");
    let path = Path::new(path);
    let plain = plain_text
        && path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
    let below = path.strip_prefix(root).ok()?;
    if !plain || below.as_os_str().is_empty() {
        return None;
    }
    let mut at = root.to_path_buf();
    for part in below.components() {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).ok()?;
        if !meta.is_dir() {
            return None;
        }
    }
    Some(at)
}

/// The names in `folder` (`None`: it cannot be read, or it holds more than [`MAX_NAMES`]).
pub fn names(folder: &Path) -> Option<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(folder).ok()? {
        out.insert(e.ok()?.file_name().to_string_lossy().into_owned());
        if out.len() > MAX_NAMES {
            return None;
        }
    }
    Some(out)
}

/// A new id: [`ID_LEN`] lower-case hex digits from the system's random source.
fn new_id(taken: &BTreeMap<String, PathBuf>) -> String {
    use std::hash::{BuildHasher, Hasher};
    loop {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        h.write_u128(since.map_or(0, |d| d.as_nanos()));
        h.write_usize(taken.len());
        let id = format!("{:016x}", h.finish());
        if id.len() == ID_LEN && !taken.contains_key(&id) {
            return id;
        }
    }
}

/// How [`Watches::watch`] went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added {
    /// Watched under this id.
    Id(String),
    /// Too many folders are watched.
    TooMany,
}

impl Watches {
    /// The watches kept earlier.
    pub fn from_kept(kept: Kept) -> Self {
        let seen = kept.folders.keys().map(|id| (id.clone(), None)).collect();
        Self { kept, seen }
    }

    /// What is kept on disk.
    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// Watches the (allowed) folder `path`: its id, the same again for a folder watched already.
    pub fn watch(&mut self, path: PathBuf) -> Added {
        if let Some((id, _)) = self.kept.folders.iter().find(|(_, p)| **p == path) {
            return Added::Id(id.clone());
        }
        if self.kept.folders.len() >= MAX_WATCHED {
            return Added::TooMany;
        }
        let id = new_id(&self.kept.folders);
        self.kept.folders.insert(id.clone(), path);
        self.seen.insert(id.clone(), None);
        Added::Id(id)
    }

    /// Stops watching `id`; whether it was watched.
    pub fn unwatch(&mut self, id: &str) -> bool {
        self.seen.remove(id);
        is_id(id) && self.kept.folders.remove(id).is_some()
    }

    /// Looks at every watched folder: the ids of those with a name that was not there at the
    /// last look. The first look at a folder only notes what is there; a folder that cannot be
    /// read is noted as unread (it starts over when it can be read again).
    pub fn look(&mut self, root: &Path) -> Vec<String> {
        let mut new = Vec::new();
        for (id, path) in &self.kept.folders {
            // checked again at every look: a folder replaced by a link is not followed
            let now = path
                .to_str()
                .and_then(|p| allowed(p, root))
                .and_then(|p| names(&p));
            let before = self.seen.insert(id.clone(), now.clone()).flatten();
            if let (Some(before), Some(now)) = (before, now) {
                if !now.is_subset(&before) {
                    new.push(id.clone());
                }
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("folderwatch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("areas/documents/invoices/sub")).unwrap();
        d
    }

    #[test]
    fn only_real_folders_below_the_root_are_allowed() {
        let d = tmp("allowed");
        let root = d.join("areas");
        let inv = root.join("documents/invoices");
        assert_eq!(allowed(inv.to_str().unwrap(), &root), Some(inv.clone()));
        std::fs::write(root.join("documents/a.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&inv, root.join("documents/link")).unwrap();
        std::fs::create_dir_all(d.join("outside")).unwrap();
        for bad in [
            root.to_str().unwrap().to_owned(),
            format!("{}/documents/a.txt", root.display()),
            format!("{}/documents/link", root.display()),
            format!("{}/documents/link/sub", root.display()),
            format!("{}/documents/../documents/invoices", root.display()),
            format!("{}/documents/./invoices", root.display()),
            format!("{}/outside", d.display()),
            "documents/invoices".to_owned(),
            format!("{}/documents/missing", root.display()),
        ] {
            assert_eq!(allowed(&bad, &root), None, "{bad}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_new_name_is_told_once_and_the_first_look_only_notes() {
        let d = tmp("look");
        let root = d.join("areas");
        let inv = root.join("documents/invoices");
        let mut w = Watches::default();
        let Added::Id(id) = w.watch(inv.clone()) else {
            panic!("not watched")
        };
        assert!(is_id(&id));
        assert_eq!(
            w.watch(inv.clone()),
            Added::Id(id.clone()),
            "same folder, same id"
        );
        std::fs::write(inv.join("old.pdf"), "x").unwrap();
        assert!(w.look(&root).is_empty(), "first look notes only");
        assert!(w.look(&root).is_empty(), "nothing new");
        std::fs::write(inv.join("new.pdf"), "x").unwrap();
        assert_eq!(w.look(&root), vec![id.clone()]);
        assert!(w.look(&root).is_empty(), "told once");
        // counter-check: a file in a folder below, a removed file, changed content: nothing
        std::fs::write(inv.join("sub/deep.pdf"), "x").unwrap();
        std::fs::remove_file(inv.join("old.pdf")).unwrap();
        std::fs::write(inv.join("new.pdf"), "changed").unwrap();
        assert!(w.look(&root).is_empty());
        // replaced by a link: not followed, and nothing is told
        std::fs::remove_dir_all(&inv).unwrap();
        std::fs::create_dir_all(d.join("elsewhere")).unwrap();
        std::fs::write(d.join("elsewhere/x.pdf"), "x").unwrap();
        std::os::unix::fs::symlink(d.join("elsewhere"), &inv).unwrap();
        assert!(w.look(&root).is_empty());
        assert!(w.unwatch(&id) && !w.unwatch(&id));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn at_most_so_many_folders_and_the_kept_list_survives() {
        let d = tmp("many");
        let root = d.join("areas");
        let mut w = Watches::default();
        for i in 0..MAX_WATCHED {
            let p = root.join(format!("f{i}"));
            std::fs::create_dir_all(&p).unwrap();
            assert!(matches!(w.watch(p), Added::Id(_)));
        }
        let extra = root.join("extra");
        std::fs::create_dir_all(&extra).unwrap();
        assert_eq!(w.watch(extra), Added::TooMany);
        let again = Watches::from_kept(w.kept().clone());
        assert_eq!(again.kept(), w.kept());
        let _ = std::fs::remove_dir_all(d);
    }
}
