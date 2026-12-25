//! Crash recovery: while a document has unsaved changes the app keeps a copy of it in its own
//! data folder – never beside the person's file. Saving, discarding or closing removes it. When
//! the app opens and finds a copy newer than the file, it offers to bring the changes back - the
//! file itself is never touched until the person saves.
//!
//! Every window has a copy of its own ([`ultar_office::slots`]), also when two windows show the
//! same document or two new ones: the copy of a window that still runs is never offered. Copies of
//! versions before that lay beside the document (`.<name>.autosave.docx`); they are still found.

use crate::place::NEW_IN;
use crate::state::{Doc, DocError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use ultar_office::slots::{self, Slot};

/// How often a changed document is copied.
pub const INTERVAL: Duration = Duration::from_secs(20);
/// The ending of a copy.
const COPY: &str = "docx";

/// This window's copy. Without a folder nothing is kept.
#[derive(Default)]
pub struct Recovery {
    dir: Option<PathBuf>,
    slot: Option<Slot>,
    /// The state of the document the copy holds.
    copied: Option<u64>,
    last: Option<Duration>,
}

/// Where versions before the slots kept the copy of a document.
fn beside(doc: Option<&Path>, areas: &Path) -> PathBuf {
    match doc.and_then(|p| Some((p.parent()?, p.file_name()?.to_string_lossy().into_owned()))) {
        Some((dir, name)) => dir.join(format!(".{name}.autosave.docx")),
        None => areas.join(NEW_IN).join(".untitled.autosave.docx"),
    }
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Whether `copy` is newer than the document's file (or the file is gone).
fn newer(copy: &Path, doc: Option<&Path>) -> bool {
    match (modified(copy), doc.and_then(modified)) {
        (Some(copy), Some(file)) => copy > file,
        (copy, None) => copy.is_some(),
        (None, _) => false,
    }
}

impl Recovery {
    /// Copies go into `dir`.
    pub fn new(dir: PathBuf) -> Recovery {
        Recovery {
            dir: Some(dir),
            ..Recovery::default()
        }
    }

    /// The copy to offer for `doc` (the document's file, or `None` for an untitled document):
    /// one a window that did not end in order left, newer than the file. It is this window's
    /// from now on; copies older than the file go.
    pub fn find(&mut self, doc: Option<&Path>, areas: &Path) -> Option<PathBuf> {
        let dir = self.dir.clone()?;
        self.slot = None;
        self.adopt(&dir, doc, &beside(doc, areas));
        for slot in slots::orphans(&dir, doc, COPY) {
            let copy = slot.file(COPY);
            if newer(&copy, doc) {
                self.slot = Some(slot);
                return Some(copy);
            }
            slot.remove(&[COPY]);
        }
        None
    }

    /// Moves a copy of an older version of the app into a slot.
    fn adopt(&self, dir: &Path, doc: Option<&Path>, old: &Path) {
        let Some(at) = modified(old) else {
            return;
        };
        let moved = slots::free(dir, doc, COPY).and_then(|slot| {
            let (from, to) = (std::fs::read(old).ok()?, slot.file(COPY));
            ultar_office::replace::replace(&to, &from).ok()?;
            // it keeps its time: a copy older than the file stays older
            let file = std::fs::File::options().write(true).open(&to).ok()?;
            file.set_modified(at).ok()
        });
        if moved.is_some() {
            let _ = std::fs::remove_file(old);
        }
    }

    /// Time passes (`now` from any steady clock): writes the copy when `doc` has unsaved changes
    /// the copy does not hold, at most every [`INTERVAL`].
    pub fn tick(&mut self, doc: &Doc, now: Duration) {
        if !doc.dirty() || self.copied == Some(doc.revision()) {
            return;
        }
        if self.last.is_some_and(|t| now.saturating_sub(t) < INTERVAL) {
            return;
        }
        self.last = Some(now);
        if self.write(doc).is_some() {
            self.copied = Some(doc.revision());
        }
    }

    /// Writes the copy of `doc` now.
    pub fn write(&mut self, doc: &Doc) -> Option<PathBuf> {
        if self.slot.is_none() {
            self.slot = slots::free(self.dir.as_deref()?, doc.path.as_deref(), COPY);
        }
        let copy = self.slot.as_ref()?.file(COPY);
        ultar_office::replace::replace(&copy, &doc.docx_bytes().ok()?).ok()?;
        Some(copy)
    }

    /// Removes the copy: the document is saved, replaced or closed, or its changes were given
    /// up. The next copy may belong to another document.
    pub fn clear(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.remove(&[COPY]);
        }
        self.copied = None;
        self.last = None;
    }

    /// The person did not answer: the found copy stays for the next start.
    pub fn leave(&mut self) {
        self.slot = None;
    }

    /// The person took the found copy: the document holds it unsaved, and the copy stays until
    /// the document is saved or given up.
    pub fn taken(&mut self, doc: &Doc) {
        self.copied = Some(doc.revision());
    }
}

/// Replaces the content of `doc` with the copy; the document stays unsaved and keeps its name.
pub fn restore(doc: &mut Doc, copy: &Path) -> Result<(), DocError> {
    let bytes = std::fs::read(copy).map_err(|e| DocError::of(&e))?;
    let document = ultar_office::docx::read(&bytes).map_err(|_| DocError::Damaged)?;
    let (path, zoom, page_view) = (doc.path.clone(), doc.zoom, doc.page_view);
    *doc = Doc::from_document(document);
    doc.path = path;
    doc.zoom = zoom;
    doc.page_view = page_view;
    doc.dirty = true;
    Ok(())
}

/// The folder of the copies ([`slots::default_dir`]).
pub fn default_dir() -> Option<PathBuf> {
    slots::default_dir("ultar-doc")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ultar-doc-rec-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(d.join(NEW_IN));
        d
    }

    fn recovery(areas: &Path) -> Recovery {
        Recovery::new(areas.join("data"))
    }

    fn copies(areas: &Path) -> usize {
        std::fs::read_dir(areas.join("data")).map_or(0, |d| {
            let docx = |p: &PathBuf| p.extension().is_some_and(|x| x == COPY);
            d.filter_map(|e| Some(e.ok()?.path())).filter(docx).count()
        })
    }

    #[test]
    fn a_copy_waits_for_a_change_and_for_the_interval() {
        let areas = dir("timer");
        let (mut d, mut r) = (Doc::new(), recovery(&areas));
        r.tick(&d, Duration::from_secs(0));
        assert_eq!(copies(&areas), 0, "nothing changed");
        d.insert("x");
        r.tick(&d, Duration::from_secs(1));
        assert_eq!(copies(&areas), 1);
        let copy = r.slot.as_ref().map(|s| s.file(COPY)).unwrap_or_default();
        let held = |copy: &Path| {
            let mut read = Doc::new();
            restore(&mut read, copy).ok()?;
            read.item_text(0, None)
        };
        d.insert("y");
        r.tick(&d, Duration::from_secs(5));
        assert_eq!(held(&copy).as_deref(), Some("x"), "interval not over");
        r.tick(&d, Duration::from_secs(30));
        assert_eq!(held(&copy).as_deref(), Some("xy"));
        let _ = std::fs::remove_dir_all(&areas);
    }

    #[test]
    fn a_crash_leaves_a_copy_that_brings_the_changes_back() {
        let areas = dir("crash");
        let file = areas.join(NEW_IN).join("letter.docx");
        let (mut d, mut r) = (Doc::new(), recovery(&areas));
        d.insert("saved text");
        assert!(d.save_as(&file).is_ok());
        std::thread::sleep(Duration::from_millis(30));
        d.insert(" and more typed after");
        let copy = r.write(&d).unwrap_or_default();
        assert!(copy.exists() && !copy.starts_with(areas.join(NEW_IN)));
        // the window that wrote it runs: a second one is not offered it
        let mut other = recovery(&areas);
        assert_eq!(other.find(Some(&file), &areas), None);
        // "crash": a new app instance opens the file.
        drop(r);
        let mut again = Doc::open(&file).unwrap_or_default();
        assert_eq!(again.item_text(0, None).as_deref(), Some("saved text"));
        assert_eq!(other.find(Some(&file), &areas), Some(copy.clone()));
        assert!(restore(&mut again, &copy).is_ok());
        assert_eq!(
            again.item_text(0, None).as_deref(),
            Some("saved text and more typed after")
        );
        assert!(again.dirty() && again.path.as_deref() == Some(file.as_path()));
        assert!(copy.exists(), "the copy stays until the document is saved");
        other.clear();
        assert!(!copy.exists());
        let _ = std::fs::remove_dir_all(&areas);
    }

    #[test]
    fn an_older_copy_is_dropped_and_clearing_removes_it() {
        let areas = dir("old");
        let file = areas.join(NEW_IN).join("a.docx");
        let mut d = Doc::new();
        d.insert("x");
        d.path = Some(file.clone());
        let mut r = recovery(&areas);
        assert!(r.write(&d).is_some());
        r.leave();
        std::thread::sleep(Duration::from_millis(30));
        assert!(d.save_as(&file).is_ok());
        assert_eq!(r.find(Some(&file), &areas), None, "the file is newer");
        assert_eq!(copies(&areas), 0);
        assert!(r.write(&Doc::new()).is_some());
        r.leave();
        assert!(r.find(None, &areas).is_some());
        r.clear();
        assert_eq!(r.find(None, &areas), None);
        let _ = std::fs::remove_dir_all(&areas);
    }

    #[test]
    fn a_copy_beside_the_document_of_an_older_version_is_found_once() {
        let areas = dir("beside");
        let file = areas.join(NEW_IN).join("a.docx");
        let mut d = Doc::new();
        d.insert("before the update");
        let bytes = d.docx_bytes().unwrap_or_default();
        for (doc, old) in [
            (Some(file.as_path()), ".a.docx.autosave.docx"),
            (None, ".untitled.autosave.docx"),
        ] {
            let old = areas.join(NEW_IN).join(old);
            assert!(std::fs::write(&old, &bytes).is_ok());
            let mut r = recovery(&areas);
            let copy = r.find(doc, &areas).unwrap_or_default();
            assert!(copy.exists() && !old.exists());
            let mut back = Doc::new();
            assert!(restore(&mut back, &copy).is_ok());
            assert_eq!(
                back.item_text(0, None).as_deref(),
                Some("before the update")
            );
            r.clear();
        }
        // one older than the file is not offered after the move either
        let old = areas.join(NEW_IN).join(".a.docx.autosave.docx");
        assert!(std::fs::write(&old, &bytes).is_ok());
        std::thread::sleep(Duration::from_millis(30));
        assert!(d.save_as(&file).is_ok());
        assert_eq!(recovery(&areas).find(Some(&file), &areas), None);
        assert!(!old.exists() && copies(&areas) == 0);
        let _ = std::fs::remove_dir_all(&areas);
    }
}
