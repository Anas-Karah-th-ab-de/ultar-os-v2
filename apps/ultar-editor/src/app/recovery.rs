//! Unsaved text that comes back: at the start the editor offers a copy an earlier window left
//! (a crash, a power cut, the end of the session), while it runs it keeps its own copy up to
//! date ([`crate::recover`]).

use super::*;
use crate::recover::Recovery;
use std::time::Duration;

impl Editor {
    /// Keeps copies of unsaved text in `dir` from now on, and offers one that an earlier
    /// window left behind. A start without a file also finds the copy of a file: that file
    /// is opened with the question over it.
    pub fn set_recovery(&mut self, dir: PathBuf) -> Result<(), UiError> {
        self.keep_copies(dir);
        let start = self.doc.path.clone();
        if start.is_none() && (self.doc.has_place() || self.doc.dirty()) {
            return Ok(());
        }
        let Some(found) = self.recovery.find(start.as_deref()) else {
            return Ok(());
        };
        if start.is_none() {
            let inside = found.path.as_deref();
            let inside = inside.filter(|p| p.starts_with(&self.areas));
            if let Some(doc) = inside.and_then(|p| Doc::open(p).ok()) {
                self.doc = doc;
                let title = self.title();
                self.out.push(Out::Title(title));
            }
        }
        if self.doc.path.is_some() && found.text == self.doc.buffer.text {
            // the file already holds this text (saved, but the end came before the clearing)
            self.recovery.clear();
            return self.rebuild();
        }
        self.found = Some(found);
        self.ask = Some(Ask::Recover);
        self.rebuild()
    }

    /// Keeps copies of unsaved text in `dir` without looking for an older one (the start says
    /// something else first: the file could not be opened).
    pub fn keep_copies(&mut self, dir: PathBuf) {
        self.recovery = Recovery::new(dir);
    }

    /// Time passes (`now` from any steady clock).
    pub fn tick(&mut self, now: Duration) {
        if self.found.is_none() {
            self.recovery.tick(&self.doc, now);
        }
    }

    /// The window closes in order: nothing unsaved is left that the person wants back.
    pub fn closed(&mut self) {
        self.recovery.clear();
    }

    /// "Restore": the text of the copy, unsaved, as one undo step.
    pub(super) fn recover_take(&mut self) -> Result<(), UiError> {
        self.ask = None;
        if let Some(found) = self.found.take() {
            self.doc.restore(&found.text, found.name.as_deref());
            self.recovery.taken(&self.doc);
            self.view.first = 0;
            self.message = Some(Label::key("editor.recover.done"));
            let title = self.title();
            self.out.push(Out::Title(title));
        }
        self.rebuild()
    }

    /// "Discard copy".
    pub(super) fn recover_discard(&mut self) -> Result<(), UiError> {
        self.found = None;
        self.recovery.clear();
        self.rebuild()
    }

    /// Cancel or Escape: the copy is offered again at the next start.
    pub(super) fn recover_later(&mut self) {
        if self.found.take().is_some() {
            self.recovery.leave();
        }
    }
}
