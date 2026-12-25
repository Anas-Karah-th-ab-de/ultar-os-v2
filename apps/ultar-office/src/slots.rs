//! Places for the copies of unsaved changes, one per window. Editor, word processor and
//! spreadsheet keep such a copy in the app's own data folder while a document has changes
//! that are not saved, and offer it at the next start.
//!
//! Several windows of an app are several processes that share that folder. Without a rule of
//! their own a second window would offer – and then remove – the copy of a window that still
//! runs. So a copy lives in a *slot* (`<id>-<n>`), and a window holds the lock of its slot as
//! long as it runs: a copy whose slot is locked belongs to a running window and is never
//! offered. The lock goes with the process, also when it crashes.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// Copies beside each other: windows of the same document, and tabs without a file.
const SLOTS: u32 = 64;
/// The id of documents without a path (new, or handed over open by the picker).
const UNTITLED: &str = "untitled";
/// The ending of the lock file beside a copy.
const LOCK: &str = "lock";

/// A slot this window owns.
#[derive(Debug)]
pub struct Slot {
    base: PathBuf,
    /// Held as long as the window lives (closing the file gives the lock back).
    _lock: File,
    /// The file system knows locks: nobody else holds the slot.
    alone: bool,
}

impl Slot {
    /// Takes `base` unless another window holds it.
    pub fn take(base: PathBuf) -> Option<Slot> {
        let path = base.with_extension(LOCK);
        let lock = File::create(&path).ok()?;
        let alone = match lock.try_lock() {
            Err(TryLockError::WouldBlock) => return None,
            // a file system without locks: the copy is worth more than the exclusion
            Err(TryLockError::Error(_)) => false,
            Ok(()) => true,
        };
        // the window before may have removed the file between the opening and the lock: this
        // lock then keeps nobody away from the slot
        (!alone || same_file(&lock, &path)).then_some(Slot {
            base,
            _lock: lock,
            alone,
        })
    }

    /// Like [`Slot::take`], but only where a lock really keeps others away.
    pub fn take_alone(base: PathBuf) -> Option<Slot> {
        Slot::take(base).filter(|slot| slot.alone)
    }

    /// The slot's name in its folder ([`named`] finds it again).
    pub fn name(&self) -> Option<String> {
        let name = self.base.file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    /// The slot's file with the ending `ext`.
    pub fn file(&self, ext: &str) -> PathBuf {
        self.base.with_extension(ext)
    }

    /// Removes the slot's files with the endings `exts`, and its lock last.
    pub fn remove(self, exts: &[&str]) {
        for ext in exts.iter().chain([&LOCK]) {
            let _ = std::fs::remove_file(self.file(ext));
        }
    }
}

#[cfg(unix)]
fn same_file(open: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let of = |m: std::fs::Metadata| (m.dev(), m.ino());
    match (open.metadata(), std::fs::metadata(path)) {
        (Ok(a), Ok(b)) => of(a) == of(b),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(_: &File, path: &Path) -> bool {
    path.exists()
}

/// The id of a document's copies: 64-bit FNV-1a of its path, in hex.
pub fn id_of(path: Option<&Path>) -> String {
    let Some(path) = path else {
        return UNTITLED.to_owned();
    };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in path.to_string_lossy().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn bases(dir: &Path, id: &str) -> Vec<PathBuf> {
    (0..SLOTS).map(|n| dir.join(format!("{id}-{n}"))).collect()
}

/// [`bases`], and the one place a document had before there were slots.
fn with_old(dir: &Path, id: &str) -> Vec<PathBuf> {
    let mut all = bases(dir, id);
    all.push(dir.join(id));
    all
}

/// The slots of the document `path` whose copy (`<slot>.<ext>`) no running window owns, each
/// taken for this window as it is looked at (drop those that are not wanted).
pub fn orphans<'a>(
    dir: &Path,
    path: Option<&Path>,
    ext: &'a str,
) -> impl Iterator<Item = Slot> + use<'a> {
    of_bases(with_old(dir, &id_of(path)), ext)
}

/// The same for the copies of every document in `dir` (a start without a file).
pub fn orphans_of_any<'a>(dir: &Path, ext: &'a str) -> impl Iterator<Item = Slot> + use<'a> {
    let entries = std::fs::read_dir(dir).into_iter().flatten();
    let mut found: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .map(|p| p.with_extension(""))
        .collect();
    found.sort();
    of_bases(found, ext)
}

fn of_bases<'a>(bases: Vec<PathBuf>, ext: &'a str) -> impl Iterator<Item = Slot> + use<'a> {
    let with_copy = move |base: &PathBuf| base.with_extension(ext).is_file();
    bases.into_iter().filter(with_copy).filter_map(Slot::take)
}

/// The slot called `name` ([`Slot::name`]): `None` when it has no copy (`<slot>.<ext>`) or a
/// running window owns it.
pub fn named(dir: &Path, name: &str, ext: &str) -> Option<Slot> {
    let plain = !name.is_empty() && !name.contains(['/', '.']);
    let base = plain.then(|| dir.join(name))?;
    let there = base.with_extension(ext).is_file();
    there.then_some(base).and_then(Slot::take)
}

/// A slot without a copy for the document `path`, owned by this window from now on.
pub fn free(dir: &Path, path: Option<&Path>, ext: &str) -> Option<Slot> {
    std::fs::create_dir_all(dir).ok()?;
    let empty = |base: &PathBuf| !base.with_extension(ext).exists();
    let mut bases = bases(dir, &id_of(path)).into_iter().filter(empty);
    bases.find_map(Slot::take)
}

/// The folder of `app`'s copies, in its [`data_dir`].
pub fn default_dir(app: &str) -> Option<PathBuf> {
    Some(data_dir(app)?.join("recover"))
}

/// The own data of `app` (`$XDG_DATA_HOME`, else `~/.local/share`); `None` when it has none.
pub fn data_dir(app: &str) -> Option<PathBuf> {
    let var = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share")))?;
    Some(base.join(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-slots-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_copy_is_offered_only_when_its_window_is_gone() {
        let d = dir("owned");
        let doc = Path::new("/areas/documents/a.xlsx");
        let first = free(&d, Some(doc), "xlsx").unwrap();
        std::fs::write(first.file("xlsx"), b"one").unwrap();
        // the first window runs: a second one of the same document has a place of its own
        assert_eq!(orphans(&d, Some(doc), "xlsx").count(), 0);
        assert_eq!(orphans_of_any(&d, "xlsx").count(), 0);
        let second = free(&d, Some(doc), "xlsx").unwrap();
        assert_ne!(first.file("xlsx"), second.file("xlsx"));
        std::fs::write(second.file("xlsx"), b"two").unwrap();
        // giving the second up leaves the first alone
        second.remove(&["xlsx"]);
        assert_eq!(std::fs::read(first.file("xlsx")).unwrap(), b"one");
        // the first dies: its copy is offered, once per looking window
        drop(first);
        let found: Vec<Slot> = orphans(&d, Some(doc), "xlsx").collect();
        assert_eq!(found.len(), 1);
        assert_eq!(
            orphans(&d, Some(doc), "xlsx").count(),
            0,
            "taken by this one"
        );
        assert_eq!(orphans(&d, None, "xlsx").count(), 0, "another document");
        drop(found);
        assert_eq!(orphans_of_any(&d, "xlsx").count(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_whose_file_is_gone_owns_nothing() {
        let d = dir("gone");
        let base = d.join("untitled-0");
        std::fs::create_dir_all(&d).unwrap();
        let open = File::create(base.with_extension(LOCK)).unwrap();
        std::fs::remove_file(base.with_extension(LOCK)).unwrap();
        assert!(!same_file(&open, &base.with_extension(LOCK)));
        std::fs::write(base.with_extension(LOCK), b"").unwrap();
        assert!(!same_file(&open, &base.with_extension(LOCK)), "a new one");
        assert!(Slot::take(base).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_slot_is_found_again_by_its_name() {
        let d = dir("named");
        let one = free(&d, None, "txt").unwrap();
        assert_eq!(one.name().as_deref(), Some("untitled-0"));
        assert!(Slot::take_alone(d.join("untitled-0")).is_none(), "held");
        std::fs::write(one.file("txt"), "x").unwrap();
        assert!(named(&d, "untitled-0", "txt").is_none(), "held");
        drop(one);
        // the window is gone (a crash): the next one finds what it left
        for not_a_name in ["", "untitled-1", "../named/untitled-0", "untitled-0.txt"] {
            assert!(named(&d, not_a_name, "txt").is_none(), "{not_a_name:?}");
        }
        let two = named(&d, "untitled-0", "txt").unwrap();
        assert_eq!(std::fs::read_to_string(two.file("txt")).unwrap(), "x");
        two.remove(&["txt"]);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn ids_name_the_path_and_nothing_else() {
        assert_eq!(id_of(None), "untitled");
        let id = id_of(Some(Path::new("/areas/documents/a.xlsx")));
        assert_eq!(id.len(), 16);
        assert_ne!(id, id_of(Some(Path::new("/areas/documents/b.xlsx"))));
    }
}
