//! What comes back: the tabs of the windows that were open last ([`crate::session`]) with the
//! text that was not saved, and copies of unsaved text no session knows – those are offered
//! ([`crate::recover`]). While the window runs every document keeps its own copy up to date.

use super::*;
use crate::recover::{Found, Recovery};
use crate::session::{Entry, Session, Store};
use std::path::{Component, Path};

/// The copies of the window.
#[derive(Default)]
pub(super) struct Keep {
    /// Where they are written (`None`: nowhere).
    pub(super) dir: Option<PathBuf>,
    /// The shown document's.
    pub(super) recovery: Recovery,
    /// The copy found at the start, while it is asked about.
    pub(super) found: Option<Found>,
}

impl Editor {
    /// The start of the window, with the app's own `data`: the tabs of the last session come
    /// back beside the document it was started with (`asked`), or in place of a new one. A
    /// copy of unsaved text that belongs to none of them is offered.
    pub fn restore(&mut self, data: &Path, asked: bool) -> Result<(), UiError> {
        self.keep_copies(data.join("recover"));
        let mut store = Store::new(data.join("session"));
        let session = store.take();
        self.shelf.store = Some(store);
        let gone = self.bring_back(session, asked)?;
        if !gone.is_empty() {
            let names = gone.join(", ");
            self.say(Label::key_with("editor.session.gone", &[("names", &names)]))?;
        }
        if asked {
            // a copy of another file waits for a start without one
            return self.offer_copy_of_shown();
        }
        let mut recovery = self.fresh_recovery();
        let Some(found) = recovery.find(None) else {
            return Ok(());
        };
        let doc = self.file_of(&found).unwrap_or_default();
        self.add_doc(doc)?;
        self.keep.recovery = recovery;
        self.offer(found)
    }

    /// Lays the tabs of `session` on the shelf; the names of those that cannot come back.
    fn bring_back(&mut self, session: Session, asked: bool) -> Result<Vec<String>, UiError> {
        let (mut tabs, mut gone, mut shown) = (Vec::new(), Vec::new(), 0);
        for (i, entry) in session.tabs.into_iter().enumerate() {
            if i <= session.shown {
                shown = tabs.len();
            }
            match self.tab_of(entry) {
                Ok(tab) => tabs.push(tab),
                Err(name) => gone.extend(name),
            }
        }
        if tabs.is_empty() {
            return Ok(gone);
        }
        shown = shown.min(tabs.len() - 1);
        self.shelf.tabs = tabs;
        // behind the others: the document the window was started with, or an empty one
        self.shelf.shown = self.shelf.tabs.len();
        if !asked || self.doc.untouched() {
            let message = self.message.take();
            self.show_tab(shown)?;
            // the empty document goes again
            self.shelf.tabs.pop();
            self.message = message.or(self.message.take());
        } else if let Some(same) = self.tab_with(&self.doc).filter(|i| *i != self.shelf.shown) {
            // the last session has this file open: its tab, at the line that was asked for
            let line = self.doc.caret().line;
            self.show_tab(same)?;
            self.shelf.tabs.pop();
            if line > 0 {
                self.doc.go_to_line(line);
            }
        }
        self.titled()?;
        self.rebuild()?;
        Ok(gone)
    }

    /// A tab for `entry` that reads its file when it is shown; `Err` with its name when there
    /// is neither a file nor a copy of its text.
    fn tab_of(&self, mut entry: Entry) -> Result<tabs::Tab, Option<String>> {
        let mut recovery = self.fresh_recovery();
        let adopted = entry.copy.take().filter(|name| recovery.adopt(name));
        entry.copy = adopted;
        let inside = |p: &Path| {
            let up = p.components().any(|c| c == Component::ParentDir);
            p.starts_with(&self.areas) && !up
        };
        let here = entry
            .path
            .as_deref()
            .is_some_and(|p| inside(p) && p.is_file());
        let tab = tabs::Tab {
            recovery,
            waiting: Some(entry),
            ..tabs::Tab::default()
        };
        if here || tab.dirty() {
            Ok(tab)
        } else {
            Err(tab.name())
        }
    }

    /// The file a found copy belongs to, if it lies in the app's places and can be read.
    fn file_of(&self, found: &Found) -> Option<Doc> {
        let inside = found.path.as_deref();
        let inside = inside.filter(|p| p.starts_with(&self.areas));
        inside.and_then(|p| Doc::open(p).ok())
    }

    /// Offers the copy of the shown file an earlier window left.
    fn offer_copy_of_shown(&mut self) -> Result<(), UiError> {
        let path = self.doc.path.clone().filter(|_| !self.doc.dirty());
        let found = path.and_then(|p| self.keep.recovery.find(Some(&p)));
        found.map_or(Ok(()), |found| self.offer(found))
    }

    /// Asks about the copy `found`, which the shown document owns now.
    fn offer(&mut self, found: Found) -> Result<(), UiError> {
        if self.doc.path.is_some() && found.text == self.doc.buffer.text {
            // the file already holds this text (saved, but the end came before the clearing)
            self.keep.recovery.clear();
            return self.rebuild();
        }
        self.keep.found = Some(found);
        self.ask = Some(Ask::Recover);
        self.rebuild()
    }

    /// Keeps copies of unsaved text in `dir` from now on, and offers one that an earlier
    /// window left behind. A start without a file also finds the copy of a file: that file
    /// is opened with the question over it.
    pub fn set_recovery(&mut self, dir: PathBuf) -> Result<(), UiError> {
        self.keep_copies(dir);
        let start = self.doc.path.clone();
        if start.is_none() && (self.doc.has_place() || self.doc.dirty()) {
            return Ok(());
        }
        let Some(found) = self.keep.recovery.find(start.as_deref()) else {
            return Ok(());
        };
        if start.is_none() {
            if let Some(doc) = self.file_of(&found) {
                self.doc = doc;
                self.titled()?;
            }
        }
        self.offer(found)
    }

    /// Keeps copies of unsaved text in `dir` without looking for an older one (the start says
    /// something else first: the file could not be opened).
    pub fn keep_copies(&mut self, dir: PathBuf) {
        self.keep.recovery = Recovery::new(dir.clone());
        self.keep.dir = Some(dir);
    }

    /// "Restore": the text of the copy, unsaved, as one undo step.
    pub(super) fn recover_take(&mut self) -> Result<(), UiError> {
        self.ask = None;
        if let Some(found) = self.keep.found.take() {
            self.doc.restore(&found.text, found.name.as_deref());
            self.keep.recovery.taken(&self.doc);
            self.view.first = 0;
            self.message = Some(Label::key("editor.recover.done"));
            self.titled()?;
        }
        self.rebuild()
    }

    /// "Discard copy".
    pub(super) fn recover_discard(&mut self) -> Result<(), UiError> {
        self.keep.found = None;
        self.keep.recovery.clear();
        self.rebuild()
    }

    /// Cancel or Escape: the copy is offered again at the next start.
    pub(super) fn recover_later(&mut self) {
        if self.keep.found.take().is_some() {
            self.keep.recovery.leave();
        }
    }
}
