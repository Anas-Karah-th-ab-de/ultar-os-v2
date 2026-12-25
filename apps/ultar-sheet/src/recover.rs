//! A copy of unsaved changes for crash recovery. While there are unsaved changes the window
//! writes the workbook, now and then, to a file in the recovery folder; a save or a closed
//! window without changes removes it. On the next start of the same file (or of a new
//! workbook) the window finds the copy and offers it.
//!
//! Every window has a copy of its own ([`ultar_office::slots`]), also when two windows show the
//! same workbook or two new ones: the copy of a window that still runs is never offered.

use crate::book::Book;
use crate::file::{self, DocError};
use std::path::{Path, PathBuf};
use ultar_office::slots::{self, Slot};

/// The endings of a slot's files: the workbook, and the path it belongs to.
const DATA: &str = "xlsx";
const META: &str = "path";

/// The recovery folder and this window's copy in it.
#[derive(Debug)]
pub struct Recovery {
    dir: PathBuf,
    /// The workbook the copies are of (none: a new, never saved workbook).
    of: Option<PathBuf>,
    slot: Option<Slot>,
    last: u64,
}

/// A copy found at start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The recovery file.
    pub file: PathBuf,
    /// The workbook it belongs to (none: a new, never saved workbook).
    pub of: Option<PathBuf>,
}

/// Whether the copy in `slot` holds something the saved workbook does not.
fn newer(slot: &Slot, of: Option<&Path>) -> bool {
    let Ok(copy) = std::fs::metadata(slot.file(DATA)) else {
        return false;
    };
    let saved = of.and_then(|p| std::fs::metadata(p).ok());
    match (copy.modified(), saved.map(|s| s.modified())) {
        _ if copy.len() == 0 => false,
        (Ok(copy), Some(Ok(saved))) => copy > saved,
        _ => true,
    }
}

impl Recovery {
    /// The copies of `path` (or of a new workbook) in `dir`.
    pub fn new(dir: &Path, path: Option<&Path>) -> Recovery {
        Recovery {
            dir: dir.to_owned(),
            of: path.map(Path::to_owned),
            slot: None,
            last: 0,
        }
    }

    /// The recovery folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A copy left by a window that did not end in order (a crash), when it is newer than the
    /// saved file. It is this window's from now on; copies older than the file go.
    pub fn find(&mut self) -> Option<Found> {
        self.slot = None;
        for slot in slots::orphans(&self.dir, self.of.as_deref(), DATA) {
            if newer(&slot, self.of.as_deref()) {
                let file = slot.file(DATA);
                self.slot = Some(slot);
                let of = self.of.clone();
                return Some(Found { file, of });
            }
            slot.remove(&[DATA, META]);
        }
        None
    }

    /// Writes the copy when the workbook changed since the last copy.
    pub fn save(&mut self, book: &Book) -> Result<bool, DocError> {
        if !book.dirty() || book.version == self.last {
            return Ok(false);
        }
        if self.slot.is_none() {
            self.slot = slots::free(&self.dir, self.of.as_deref(), DATA);
        }
        let slot = self.slot.as_ref().ok_or(DocError::Io)?;
        // (not [`file::write_bytes`]: a list longer than a workbook has its copy as well)
        let bytes = ultar_office::xlsx::write(&book.wb).map_err(|_| DocError::Io)?;
        file::write_atomic(&slot.file(DATA), &bytes)?;
        if let Some(p) = &self.of {
            let _ = std::fs::write(slot.file(META), p.to_string_lossy().as_bytes());
        }
        self.last = book.version;
        Ok(true)
    }

    /// Removes the copy (the workbook was saved, or the changes were given up).
    pub fn clear(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.remove(&[DATA, META]);
        }
        self.last = 0;
    }

    /// The found copy stays where it is for the next start (the window closes before the
    /// person answered).
    pub fn leave(&mut self) {
        self.slot = None;
    }

    /// Reads a found copy.
    pub fn load(found: &Found) -> Result<ultar_office::sheet::Workbook, DocError> {
        Ok(file::open(&found.file)?.book)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-sheet-rec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_crash_leaves_a_copy_that_is_found_and_read() {
        let d = dir("crash");
        let doc = d.join("a.xlsx");
        let mut r = Recovery::new(&d.join("rec"), Some(&doc));
        let mut b = Book::new();
        // nothing changed: nothing written
        assert!(!r.save(&b).unwrap());
        b.set(0, 0, "unsaved");
        b.set(1, 0, "=1+2");
        assert!(r.save(&b).unwrap());
        // no change since: nothing again
        assert!(!r.save(&b).unwrap());
        // the window that wrote it runs: another one of the same file is not offered it
        let mut again = Recovery::new(&d.join("rec"), Some(&doc));
        assert!(again.find().is_none());
        // "restart": the window is gone, a new one of the same file finds the copy
        drop(r);
        let found = again.find().expect("copy");
        let wb = Recovery::load(&found).unwrap();
        assert_eq!(wb.sheets[0].get(0, 0), "unsaved");
        assert_eq!(wb.sheets[0].get(1, 0), "=1+2");
        // another file has its own copy
        assert!(Recovery::new(&d.join("rec"), Some(&d.join("b.xlsx")))
            .find()
            .is_none());
        // not answered: it is there for the next start
        again.leave();
        assert_eq!(again.find(), Some(found));
        // saving removes it
        again.clear();
        assert!(again.find().is_none());
    }

    #[test]
    fn two_windows_of_the_same_workbook_have_a_copy_each() {
        let d = dir("two");
        let (mut one, mut two) = (Recovery::new(&d, None), Recovery::new(&d, None));
        let mut b = Book::new();
        b.set(0, 0, "one");
        assert!(one.save(&b).unwrap());
        let mut c = Book::new();
        c.set(0, 0, "two");
        assert!(two.save(&c).unwrap());
        // the second one is saved: the first one's copy stays as it was
        two.clear();
        drop(one);
        let found = Recovery::new(&d, None).find().expect("the first one's");
        assert_eq!(Recovery::load(&found).unwrap().sheets[0].get(0, 0), "one");
    }

    #[test]
    fn a_copy_of_an_older_version_of_the_app_is_offered_too() {
        let d = dir("before");
        let mut r = Recovery::new(&d, None);
        let mut b = Book::new();
        b.set(0, 0, "kept");
        r.save(&b).unwrap();
        let file = r.slot.as_ref().unwrap().file(DATA);
        r.leave();
        std::fs::rename(file, d.join("untitled.xlsx")).unwrap();
        let mut now = Recovery::new(&d, None);
        assert_eq!(now.find().unwrap().file, d.join("untitled.xlsx"));
        now.clear();
        assert!(!d.join("untitled.xlsx").exists());
    }

    #[test]
    fn a_copy_older_than_the_saved_file_is_not_offered() {
        let d = dir("old");
        std::fs::create_dir_all(&d).unwrap();
        let doc = d.join("a.xlsx");
        let mut r = Recovery::new(&d.join("rec"), Some(&doc));
        let mut b = Book::new();
        b.set(0, 0, "x");
        r.save(&b).unwrap();
        r.leave();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&doc, b"saved later").unwrap();
        assert!(r.find().is_none());
        // and it takes no place any more
        let left = std::fs::read_dir(d.join("rec")).unwrap().count();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_list_longer_than_a_workbook_comes_back_in_its_columns() {
        let last = ultar_office::sheet_refs::MAX_ROWS;
        let mut r = Recovery::new(&dir("long"), None);
        let mut b = Book::new();
        b.set(last, 0, "first");
        b.set(last, 2, "third");
        r.save(&b).unwrap();
        r.leave();
        let back = Recovery::load(&r.find().unwrap()).unwrap();
        assert_eq!(back.sheets[0].cells, b.wb.sheets[0].cells);
    }

    #[test]
    fn a_new_workbook_has_a_copy_too() {
        let d = dir("new");
        let mut r = Recovery::new(&d, None);
        let mut b = Book::new();
        b.set(2, 2, "kept");
        r.save(&b).unwrap();
        r.leave();
        let f = r.find().unwrap();
        assert_eq!(f.of, None);
        assert_eq!(Recovery::load(&f).unwrap().sheets[0].get(2, 2), "kept");
    }
}
