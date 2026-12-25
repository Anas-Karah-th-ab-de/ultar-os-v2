//! Saving into the document's own file, and what happens when another program wrote that file
//! since it was opened or saved here: the window asks "overwrite, save a copy, or cancel"
//! ([`Ask::Outside`]) instead of overwriting silently. A copy of a file with a path goes beside
//! it under a free name (`name (2).docx`); a file that was handed over open has no place
//! beside it here, so the picker is asked where the copy goes.
//!
//! Into a file that was handed over the document is saved on a thread of its own
//! ([`ultar_pick::Saves`]): a launcher or a storage that takes its time never freezes the
//! window. Until the save has ended the document counts as unsaved, and what is typed
//! meanwhile stays unsaved.

use crate::action::Out;
use crate::app::App;
use crate::dialogs::{Ask, Purpose, Then};
use crate::state::{is_docx, Doc, DocError};
use std::path::Path;
use ultar_office::stamp::{self, Stamp};
use ultar_pick::{Ended, Kept, Next};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl Doc {
    /// `true` when another program wrote the file since it was read or last saved here
    /// (its time of change or its size differ, or it was replaced by another file).
    pub fn changed_outside(&self) -> bool {
        let now = match (&self.kept, &self.path) {
            (Some(kept), _) => Stamp::of_file(kept.file()),
            (None, Some(path)) => Stamp::of_path(path),
            (None, None) => None,
        };
        stamp::changed(self.stamp, now)
    }

    /// The document lives in the open file `kept`, called `name`, from now on: a whole
    /// `.docx` of this app, nothing of another file is missing from it.
    pub(crate) fn lives_in(&mut self, kept: Kept, name: &str) {
        self.path = None;
        self.label = Some(name.to_owned());
        self.kept = Some(kept);
        self.lossy.clear();
    }

    /// The handle a save ended with: a save replaces the file, the next one needs the new one.
    /// Another file than before, though the save failed (the launcher's answer was lost after
    /// it moved the copy), is this document's own text, not a change from outside.
    fn refresh_kept(&mut self, kept: Kept) {
        if self.kept.as_ref().and_then(|k| k.key()) != kept.key() {
            self.stamp = Stamp::of_file(kept.file());
        }
        self.kept = Some(kept);
    }

    /// The document as it was at `revision` is in its open file now; what changed since then
    /// stays unsaved.
    pub(crate) fn landed(&mut self, revision: u64) {
        self.stamp = self.kept.as_ref().and_then(|k| Stamp::of_file(k.file()));
        if revision == self.rev {
            self.dirty = false;
        }
    }
}

impl App {
    /// Saves into the document's file (asks for a place when it has none, and asks first
    /// when another program changed the file), then goes on with `then`.
    pub(crate) fn save(&mut self, then: Then) -> Result<(), UiError> {
        if self.io.saves.again(self.doc.revision(), then) {
            return Ok(());
        }
        if !self.doc.saves_in_place() {
            return self.ask_file(then, Purpose::Save);
        }
        if self.doc.changed_outside() {
            return self.ask_for(Ask::Outside { then });
        }
        self.save_over(then)
    }

    /// Saves into the document's file as it is now ("Overwrite" after the question).
    pub(crate) fn save_over(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.doc.name().unwrap_or_default();
        if self.doc.kept.is_some() {
            return self.save_kept(name, then);
        }
        let kept = !self.doc.lossy.is_empty();
        match self.doc.save() {
            Ok(()) => {
                self.io.recovery.clear();
                self.message = Some(if kept {
                    Label::key_with("doc.saved_kept", &[("name", &name)])
                } else {
                    Label::key_with("doc.saved", &[("name", &name)])
                });
                self.touch_title();
                return self.after_save(then);
            }
            Err(e) => self.message = Some(self.reason("doc.save_failed", &name, e)),
        }
        self.rebuild()
    }

    /// "Save as copy" after the question: the changed file stays as it is, the document
    /// lives in the copy from then on.
    pub(crate) fn save_copy(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.doc.name().unwrap_or_default();
        let Some(old) = self.doc.path.clone() else {
            self.io.picking = Some((Purpose::Save, then));
            self.io.out.push(Out::PickSave(stamp::copy_name(&name, 2)));
            return self.rebuild();
        };
        let copy = stamp::copy_path(&old).ok_or(DocError::BadName);
        match copy.and_then(|p| self.doc.save_as(&p).map(|()| p)) {
            Ok(path) => {
                self.io.recovery.clear();
                self.open_uri = crate::place::uri_of(&path, &self.areas);
                let shown = self.doc.name().unwrap_or_default();
                self.message = Some(Label::key_with("doc.outside.copied", &[("name", &shown)]));
                self.touch_title();
                self.after_save(then)
            }
            Err(e) => {
                self.message = Some(self.reason("doc.save_failed", &name, e));
                self.rebuild()
            }
        }
    }
}

/// Saving on a thread of its own.
impl App {
    /// Whether a file is being written (the window looks for its end more often).
    pub fn saving(&self) -> bool {
        self.io.saves.running() || self.io.exports.running()
    }

    /// The line about a file being written that takes its time or that the person waits for
    /// (the document or its PDF); it stands in the place of the last message.
    pub(crate) fn saving_said(&self) -> Option<Label> {
        let telling = self.io.saves.telling().or(self.io.exports.telling());
        let (name, then) = telling?;
        let key = match then {
            Then::Close => "doc.saving.close",
            _ => "doc.saving",
        };
        Some(Label::key_with(key, &[("name", name)]))
    }

    /// Saves into the open file the document lives in.
    fn save_kept(&mut self, name: String, then: Then) -> Result<(), UiError> {
        let kept = self.doc.kept.as_ref().ok_or(DocError::BadName);
        match kept.and_then(|k| k.twin().map_err(|e| DocError::of(&e))) {
            Ok(kept) => self.start_save(Next { kept, name, then }, false),
            Err(e) => {
                self.message = Some(self.reason("doc.save_failed", &name, e));
                self.rebuild()
            }
        }
    }

    /// Saves into the new file the person chose; the document lives there from then on.
    pub(crate) fn save_new(&mut self, next: Next<Then>) -> Result<(), UiError> {
        if self.io.saves.running() {
            self.io.saves.wait(next);
            return Ok(());
        }
        if !is_docx(Path::new(&next.name)) {
            // not a name this app writes: the new file does not stay behind empty
            return self.not_written("doc.save_failed", next, DocError::Unsupported);
        }
        self.start_save(next, true)
    }

    fn start_save(&mut self, to: Next<Then>, new: bool) -> Result<(), UiError> {
        match self.doc.docx_bytes() {
            Ok(bytes) => {
                self.doc.hist.end(&self.doc.document);
                self.io.saves.start(to, bytes, self.doc.revision(), new);
            }
            Err(e) if new => return self.not_written("doc.save_failed", to, e),
            Err(e) => {
                self.message = Some(self.reason("doc.save_failed", &to.name, e));
                return self.rebuild();
            }
        }
        // without a launcher it is done already
        self.poll_saves()
    }

    /// Writes the PDF of the document into the new file the person chose.
    pub(crate) fn export_new(&mut self, next: Next<Then>) -> Result<(), UiError> {
        if self.io.exports.running() {
            self.io.exports.wait(next);
            return Ok(());
        }
        if !next.name.to_ascii_lowercase().ends_with(".pdf") {
            return self.not_written("doc.file_failed", next, DocError::Unsupported);
        }
        let title = self.doc.name().unwrap_or_default();
        match crate::export::to_pdf(&self.doc, &title) {
            Ok(bytes) => self.io.exports.start(next, bytes, 0, true),
            Err(_) => return self.not_written("doc.file_failed", next, DocError::Io),
        }
        self.poll_saves()
    }

    /// The new file is not written: the launcher removes it again.
    fn not_written(
        &mut self,
        key: &'static str,
        next: Next<Then>,
        e: DocError,
    ) -> Result<(), UiError> {
        self.message = Some(self.reason(key, &next.name, e));
        next.kept.discard_apart();
        self.rebuild()
    }

    /// Closes the window, once a PDF that is still being written is whole (asked a second
    /// time it closes at once).
    pub(crate) fn close_window(&mut self) {
        if !self.io.exports.covers(0, Then::Close) {
            self.io.out.push(Out::Close);
        }
    }

    /// Takes the end of the files being written, and goes on with what was asked. It builds the
    /// window anew, so it waits for the person's hand.
    pub fn poll_saves(&mut self) -> Result<(), UiError> {
        if self.ui.is_busy() {
            return Ok(());
        }
        if self.io.saves.told() | self.io.exports.told() {
            self.status()?;
        }
        if let Some(ended) = self.io.exports.ended() {
            self.export_ended(ended)?;
        }
        let Some(ended) = self.io.saves.ended() else {
            return Ok(());
        };
        let (mut then, again) = (ended.then, ended.again);
        let saved = self.save_ended(ended);
        self.touch_title();
        match self.ask {
            // what is asked about is saved now: on with what the person wanted
            Some(Ask::Unsaved { then: wanted }) if !self.doc.dirty() => {
                self.ask = None;
                then = wanted;
                self.rebuild()?;
            }
            // another question keeps what was typed into it
            Some(_) => self.status()?,
            None => self.rebuild()?,
        }
        if let Some(next) = self.io.saves.waited() {
            return self.save_new(next);
        }
        if saved && !self.doc.dirty() && then != Then::Stay {
            return self.after_save(then);
        }
        if saved && self.doc.dirty() && (again || then != Then::Stay) {
            // typed on since: what was asked for holds for the document as it is now
            return self.save(then);
        }
        Ok(())
    }

    /// The document and the message follow the save; `false`: it failed.
    fn save_ended(&mut self, ended: Ended<Then>) -> bool {
        match (ended.result, ended.kept) {
            (Ok(()), Some(kept)) => {
                if ended.new {
                    self.doc.lives_in(kept, &ended.name);
                    // the app has no address for the place the person chose
                    self.open_uri = None;
                } else {
                    self.doc.refresh_kept(kept);
                }
                self.doc.landed(ended.revision);
                if !self.doc.dirty() {
                    self.io.recovery.clear();
                }
                self.message = Some(Label::key_with("doc.saved", &[("name", &ended.name)]));
                true
            }
            (result, kept) => {
                let e = result.err().map_or(DocError::Io, |e| DocError::of(&e));
                match kept {
                    Some(kept) if ended.new => kept.discard_apart(),
                    Some(kept) => self.doc.refresh_kept(kept),
                    None => {}
                }
                self.message = Some(self.reason("doc.save_failed", &ended.name, e));
                false
            }
        }
    }

    fn export_ended(&mut self, ended: Ended<Then>) -> Result<(), UiError> {
        let (said, then) = match ended.result {
            Ok(()) => (
                Label::key_with("doc.pdf.done", &[("name", &ended.name)]),
                ended.then,
            ),
            Err(e) => {
                if let Some(kept) = ended.kept {
                    kept.discard_apart();
                }
                // the window stays: the person has to see that there is no PDF
                let why = self.reason("doc.file_failed", &ended.name, DocError::of(&e));
                (why, Then::Stay)
            }
        };
        self.message = Some(said);
        self.after_export(then)
    }

    fn after_export(&mut self, then: Then) -> Result<(), UiError> {
        match self.ask {
            Some(_) => self.status()?,
            None => self.rebuild()?,
        }
        if let Some(next) = self.io.exports.waited() {
            return self.export_new(next);
        }
        if then == Then::Close {
            return self.close_requested();
        }
        Ok(())
    }
}
