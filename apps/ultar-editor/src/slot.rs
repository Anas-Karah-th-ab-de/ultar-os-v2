//! A place in the app's own data that belongs to one running window: a file name without its
//! ending, held by the lock of `<name>.lock` as long as the window lives. Another window, or
//! another process, cannot take it meanwhile; after a crash the lock is gone and the next start
//! may take what lies there.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// A place this window holds.
pub(crate) struct Slot {
    base: PathBuf,
    /// Held as long as the window lives (closing the file gives the lock back).
    _lock: File,
    /// The file system knows locks: nobody else holds the place.
    alone: bool,
}

impl Slot {
    /// Takes `base` unless another window holds it.
    pub(crate) fn take(base: PathBuf) -> Option<Slot> {
        let name = base.with_extension("lock");
        let lock = File::create(&name).ok()?;
        let alone = match lock.try_lock() {
            Err(TryLockError::WouldBlock) => return None,
            // a file system without locks: a copy of text is worth more than the exclusion
            Err(TryLockError::Error(_)) => false,
            Ok(()) => true,
        };
        // the window before removed the lock's file while this one opened it: the lock is on a
        // file nobody finds any more
        (!alone || same_file(&lock, &name)).then_some(Slot {
            base,
            _lock: lock,
            alone,
        })
    }

    /// Like [`Slot::take`], but only where a lock really keeps others away.
    pub(crate) fn take_alone(base: PathBuf) -> Option<Slot> {
        Slot::take(base).filter(|slot| slot.alone)
    }

    /// The file with the ending `ext`.
    pub(crate) fn file(&self, ext: &str) -> PathBuf {
        self.base.with_extension(ext)
    }

    /// The place's name in its folder.
    pub(crate) fn name(&self) -> Option<String> {
        let name = self.base.file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    /// Removes the files with these endings and the lock's.
    pub(crate) fn remove(&self, exts: &[&str]) {
        for ext in exts.iter().chain(&["lock"]) {
            let _ = std::fs::remove_file(self.file(ext));
        }
    }
}

fn same_file(open: &File, name: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |m: std::fs::Metadata| (m.dev(), m.ino());
    let (here, there) = (open.metadata().map(id), std::fs::metadata(name).map(id));
    matches!((here, there), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_belongs_to_one_window_until_it_ends() {
        let dir = std::env::temp_dir().join(format!("ultar-editor-slot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let one = Slot::take_alone(dir.join("a")).unwrap();
        assert!(Slot::take(dir.join("a")).is_none(), "held");
        assert_eq!(one.name().as_deref(), Some("a"));
        std::fs::write(one.file("txt"), "x").unwrap();
        drop(one);
        // the window is gone (a crash): the next one finds what it left
        let two = Slot::take(dir.join("a")).unwrap();
        assert_eq!(std::fs::read_to_string(two.file("txt")).unwrap(), "x");
        two.remove(&["txt"]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        // a lock whose file was removed is worth nothing
        let gone = File::create(dir.join("b.lock")).unwrap();
        assert!(same_file(&gone, &dir.join("b.lock")));
        std::fs::remove_file(dir.join("b.lock")).unwrap();
        assert!(!same_file(&gone, &dir.join("b.lock")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
