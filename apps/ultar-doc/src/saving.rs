//! Saving into the document's own file, and what happens when another program wrote that file
//! since it was opened or saved here: the window asks "overwrite, save a copy, or cancel"
//! ([`Ask::Outside`]) instead of overwriting silently. A copy of a file with a path goes beside
//! it under a free name (`name (2).docx`); a file that was handed over open has no place
//! beside it here, so the picker is asked where the copy goes.

use crate::action::Out;
use crate::app::App;
use crate::dialogs::{Ask, Purpose, Then};
use crate::recovery;
use crate::state::{Doc, DocError};
use ultar_office::stamp::{self, Stamp};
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
}

impl App {
    /// Saves into the document's file (asks for a place when it has none, and asks first
    /// when another program changed the file), then goes on with `then`.
    pub(crate) fn save(&mut self, then: Then) -> Result<(), UiError> {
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
        let kept = !self.doc.lossy.is_empty();
        match self.doc.save() {
            Ok(()) => {
                recovery::remove(self.doc.path.as_deref(), &self.areas);
                self.io.timer.reset();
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
                recovery::remove(Some(&old), &self.areas);
                self.io.timer.reset();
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
