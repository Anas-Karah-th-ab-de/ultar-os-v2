//! A copy of unsaved changes for crash recovery. While there are unsaved changes the window
//! writes the workbook, now and then, to a file in the recovery folder; a save or a closed
//! window without changes removes it. On the next start of the same file (or of a new
//! workbook) the window finds the copy and offers it.
//!
//! It is written on a thread of its own, from the workbook as it was at that moment: of millions
//! of cells that takes seconds, and the window goes on meanwhile. A copy nobody wants any more
//! before it is ready (the workbook was saved, or given up) does not come.
//!
//! Every window has a copy of its own ([`ultar_office::slots`]), also when two windows show the
//! same workbook or two new ones: the copy of a window that still runs is never offered.

use crate::book::Book;
use crate::file::{self, DocError};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use ultar_office::sheet::Workbook;
use ultar_office::slots::{self, Slot};

/// The endings of a slot's files: the workbook, the path it belongs to, and the workbook while it
/// is being written.
const DATA: &str = "xlsx";
const META: &str = "path";
const PART: &str = "part";

/// The recovery folder and this window's copy in it.
#[derive(Debug)]
pub struct Recovery {
    dir: PathBuf,
    /// The workbook the copies are of (none: a new, never saved workbook).
    of: Option<PathBuf>,
    slot: Option<Slot>,
    /// The change of the workbook the last copy goes up to.
    last: u64,
    writing: Option<Writing>,
}

/// A copy that is being written.
#[derive(Debug)]
struct Writing {
    /// The change of the workbook it goes up to.
    version: u64,
    place: Arc<Place>,
    done: Receiver<io::Result<()>>,
}

impl Drop for Writing {
    fn drop(&mut self) {
        self.place.give_up();
    }
}

/// Where a copy goes, as long as somebody wants it: its thread touches a file here only then.
#[derive(Debug)]
struct Place {
    data: PathBuf,
    part: PathBuf,
    meta: PathBuf,
    /// The path of the workbook.
    of: Option<PathBuf>,
    wanted: Mutex<bool>,
}

impl Place {
    /// Does `step` unless the copy was given up.
    fn while_wanted<T>(&self, step: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        match *wanted {
            true => step(),
            false => Err(io::ErrorKind::Interrupted.into()),
        }
    }

    /// From now on nothing appears here; what was written so far goes.
    fn give_up(&self) {
        let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        *wanted = false;
        let _ = std::fs::remove_file(&self.part);
    }

    /// Writes the copy: beside the last one, and in its place once it is whole and on the disk.
    fn write(&self, wb: &Workbook) -> io::Result<()> {
        // (not [`file::write_bytes`]: a list longer than a workbook has its copy as well)
        let bytes = ultar_office::xlsx::write(wb).map_err(io::Error::other)?;
        let mut part = self.while_wanted(|| File::create(&self.part))?;
        let whole = part.write_all(&bytes).and_then(|()| part.sync_all());
        let named = whole.and_then(|()| self.while_wanted(|| self.name()));
        if named.is_err() {
            let _ = self.while_wanted(|| std::fs::remove_file(&self.part));
            return named;
        }
        // (the new name should survive a power cut as well; not every file system can do that)
        if let Some(dir) = self.data.parent().and_then(|dir| File::open(dir).ok()) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    fn name(&self) -> io::Result<()> {
        std::fs::rename(&self.part, &self.data)?;
        if let Some(of) = &self.of {
            let _ = std::fs::write(&self.meta, of.to_string_lossy().as_bytes());
        }
        Ok(())
    }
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
            writing: None,
        }
    }

    /// The recovery folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A copy left by a window that did not end in order (a crash), when it is newer than the
    /// saved file. It is this window's from now on; copies older than the file go.
    pub fn find(&mut self) -> Option<Found> {
        self.leave();
        for slot in slots::orphans(&self.dir, self.of.as_deref(), DATA) {
            if newer(&slot, self.of.as_deref()) {
                let file = slot.file(DATA);
                self.slot = Some(slot);
                let of = self.of.clone();
                return Some(Found { file, of });
            }
            slot.remove(&[DATA, META, PART]);
        }
        None
    }

    /// Starts to write the copy when the workbook changed since the last one, and none is being
    /// written yet; returns whether it did.
    pub fn save(&mut self, book: &Book) -> Result<bool, DocError> {
        if self.writing() || !book.dirty() || book.version == self.last {
            return Ok(false);
        }
        if self.slot.is_none() {
            self.slot = slots::free(&self.dir, self.of.as_deref(), DATA);
        }
        let slot = self.slot.as_ref().ok_or(DocError::Io)?;
        let place = Arc::new(Place {
            data: slot.file(DATA),
            part: slot.file(PART),
            meta: slot.file(META),
            of: self.of.clone(),
            wanted: Mutex::new(true),
        });
        let (tell, done) = channel();
        let (there, wb) = (place.clone(), book.wb.clone());
        let write = move || {
            let _ = tell.send(there.write(&wb));
        };
        let thread = std::thread::Builder::new().name("sheet-copy".into());
        thread.spawn(write).map_err(|_| DocError::Io)?;
        let version = book.version;
        self.writing = Some(Writing {
            version,
            place,
            done,
        });
        Ok(true)
    }

    /// Whether a copy is being written now.
    pub fn writing(&mut self) -> bool {
        let Some(writing) = &self.writing else {
            return false;
        };
        match writing.done.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(())) => self.last = writing.version,
            // (a full disk, say: the next one tries again)
            _ => {}
        }
        self.writing = None;
        false
    }

    /// Removes the copy (the workbook was saved, or the changes were given up).
    pub fn clear(&mut self) {
        self.writing = None;
        if let Some(slot) = self.slot.take() {
            slot.remove(&[DATA, META, PART]);
        }
        self.last = 0;
    }

    /// The found copy stays where it is for the next start (the window closes before the
    /// person answered).
    pub fn leave(&mut self) {
        self.writing = None;
        self.slot = None;
    }

    /// Reads a found copy.
    pub fn load(found: &Found) -> Result<Workbook, DocError> {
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

    /// Writes the copy of `b` and waits for its end.
    fn written(r: &mut Recovery, b: &Book) -> bool {
        let begun = r.save(b).unwrap();
        while r.writing() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        begun
    }

    /// How many files `dir` holds.
    fn files(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn a_crash_leaves_a_copy_that_is_found_and_read() {
        let d = dir("crash");
        let doc = d.join("a.xlsx");
        let mut r = Recovery::new(&d.join("rec"), Some(&doc));
        let mut b = Book::new();
        // nothing changed: nothing written
        assert!(!written(&mut r, &b));
        b.set(0, 0, "unsaved");
        b.set(1, 0, "=1+2");
        assert!(written(&mut r, &b));
        // no change since: nothing again
        assert!(!written(&mut r, &b));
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
        assert!(written(&mut one, &b));
        let mut c = Book::new();
        c.set(0, 0, "two");
        assert!(written(&mut two, &c));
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
        written(&mut r, &b);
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
        written(&mut r, &b);
        r.leave();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&doc, b"saved later").unwrap();
        assert!(r.find().is_none());
        // and it takes no place any more
        assert_eq!(files(&d.join("rec")), 0);
    }

    /// What is entered while the copy is written is not in it, but in the next one.
    #[test]
    fn a_copy_has_the_workbook_as_it_was_when_it_was_begun() {
        let d = dir("while");
        let mut r = Recovery::new(&d, None);
        let mut b = Book::new();
        (0..3000).for_each(|row| b.wb.sheets[0].set(row, 0, "before"));
        b.set(3000, 0, "before");
        assert!(r.save(&b).unwrap());
        b.set(3000, 0, "after");
        // (only one at a time)
        assert!(r.writing() && !r.save(&b).unwrap());
        while r.writing() {
            std::thread::yield_now();
        }
        let file = r.slot.as_ref().unwrap().file(DATA);
        let read = || {
            Recovery::load(&Found {
                file: file.clone(),
                of: None,
            })
            .unwrap()
        };
        assert_eq!(read().sheets[0].get(3000, 0), "before");
        assert_eq!(read().sheets[0].cells.len(), 3001);
        assert!(written(&mut r, &b));
        assert_eq!(read().sheets[0].get(3000, 0), "after");
    }

    /// The workbook is saved, or closed, while its copy is still being written: none appears
    /// afterwards that the next start would offer.
    #[test]
    fn a_copy_that_was_given_up_does_not_come() {
        let d = dir("given-up");
        let mut b = Book::new();
        (0..3000).for_each(|row| b.wb.sheets[0].set(row, 0, "text"));
        b.set(0, 1, "unsaved");
        for (way, lock) in [(true, 0), (false, 1)] {
            let mut r = Recovery::new(&d, None);
            assert!(r.save(&b).unwrap());
            let place = r.writing.as_ref().unwrap().place.clone();
            match way {
                true => r.clear(),
                false => drop(r),
            }
            // (the thread holds the place as long as it runs)
            while Arc::strong_count(&place) > 1 {
                std::thread::yield_now();
            }
            assert_eq!(files(&d), lock, "but for the lock of the slot");
        }
        // given up when a part of it is on the disk
        let slot = slots::free(&d, None, DATA).unwrap();
        let place = Place {
            data: slot.file(DATA),
            part: slot.file(PART),
            meta: slot.file(META),
            of: None,
            wanted: Mutex::new(true),
        };
        std::fs::write(&place.part, "half").unwrap();
        place.give_up();
        assert!(place.while_wanted(|| place.name()).is_err());
        assert!(place.write(&b.wb).is_err());
        assert!(!place.part.exists() && !place.data.exists());
    }

    #[test]
    fn a_list_longer_than_a_workbook_comes_back_in_its_columns() {
        let last = ultar_office::sheet_refs::MAX_ROWS;
        let mut r = Recovery::new(&dir("long"), None);
        let mut b = Book::new();
        b.set(last, 0, "first");
        b.set(last, 2, "third");
        written(&mut r, &b);
        r.leave();
        let back = Recovery::load(&r.find().unwrap()).unwrap();
        assert_eq!(back.sheets[0].cells, b.wb.sheets[0].cells);
    }

    /// The copy is a workbook, whatever the file is: a list keeps its postal codes all the same.
    #[test]
    fn the_copy_of_a_list_has_every_digit() {
        let list = file::read_bytes(Path::new("a.csv"), b"PLZ,Ort\n01067,Dresden\n").unwrap();
        let mut b = Book::of(list.book, None, list.format);
        b.set(2, 0, "00100");
        let mut r = Recovery::new(&dir("digits"), None);
        written(&mut r, &b);
        r.leave();
        let back = Recovery::load(&r.find().unwrap()).unwrap();
        let (bytes, _) = file::write_bytes(&back, list.format, 0).unwrap();
        assert_eq!(bytes, b"PLZ,Ort\n01067,Dresden\n00100,\n");
    }

    #[test]
    fn a_new_workbook_has_a_copy_too() {
        let d = dir("new");
        let mut r = Recovery::new(&d, None);
        let mut b = Book::new();
        b.set(2, 2, "kept");
        written(&mut r, &b);
        r.leave();
        let f = r.find().unwrap();
        assert_eq!(f.of, None);
        assert_eq!(Recovery::load(&f).unwrap().sheets[0].get(2, 2), "kept");
    }
}
