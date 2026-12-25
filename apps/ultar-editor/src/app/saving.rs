//! Saving into a file that was handed over open: on a thread of its own, so a launcher or a
//! storage that takes its time never freezes the window (`docs/archiv/integration/file-picker.md`).
//! Until the save has ended the document counts as unsaved (the dot in the title, the
//! recovery copy); what is typed meanwhile stays unsaved and is never lost.

use super::*;
use ultar_pick::{Ended, Next, Saves};

/// The save under way, and what waits for the picker.
#[derive(Default)]
pub(super) struct Flow {
    /// What follows when the picker hands over the file a copy is saved into.
    pub(super) pick_then: Option<Then>,
    pub(super) saves: Saves<Then>,
}

impl Editor {
    /// Whether a save is under way (the window looks for its end more often).
    pub fn saving(&self) -> bool {
        self.flow.saves.running()
    }

    /// Saves into the open file the document lives in, then goes on with `then`.
    pub(super) fn save_kept(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.doc.name().unwrap_or_default();
        match self.doc.kept_twin() {
            Ok(kept) => self.start_save(Next { kept, name, then }, false),
            Err(e) => self.say(self.reason("editor.save_failed", &name, e)),
        }
    }

    /// Saves into the new file the person chose; the document lives there from then on.
    pub(super) fn save_new(&mut self, next: Next<Then>) -> Result<(), UiError> {
        if self.saving() {
            self.flow.saves.wait(next);
            return Ok(());
        }
        self.start_save(next, true)
    }

    fn start_save(&mut self, to: Next<Then>, new: bool) -> Result<(), UiError> {
        let bytes = self.doc.buffer.to_bytes();
        let revision = self.doc.revision();
        self.flow.saves.start(to, bytes, revision, new);
        // without a launcher it is done already
        self.poll_save()
    }

    /// Takes the end of the save under way, if it has ended, and goes on with what was asked.
    pub fn poll_save(&mut self) -> Result<(), UiError> {
        let Some(ended) = self.flow.saves.ended() else {
            return Ok(());
        };
        let (mut then, again) = (ended.then, ended.again);
        let saved = self.save_ended(ended);
        let title = self.title();
        self.out.push(Out::Title(title));
        match self.ask {
            // what is asked about is saved now: on with what the person wanted
            Some(Ask::Unsaved(wanted)) if !self.doc.dirty() => {
                self.ask = None;
                then = wanted;
                self.rebuild()?;
            }
            // another question keeps what was typed into it
            Some(_) => self.status()?,
            None => self.rebuild()?,
        }
        if let Some(next) = self.flow.saves.waited() {
            return self.start_save(next, true);
        }
        if saved && !self.doc.dirty() {
            return self.go_on(then);
        }
        if saved && (again || then != Then::Stay) {
            // typed on since: what was asked for holds for the text as it is now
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
                } else {
                    self.doc.refresh_kept(kept);
                }
                self.doc.landed(ended.revision);
                self.message = Some(Label::key_with("editor.saved", &[("name", &ended.name)]));
                true
            }
            (result, kept) => {
                let e = result.err().map_or(DocError::Io, |e| DocError::of(&e));
                match kept {
                    // the new file stays empty: the launcher removes it again
                    Some(kept) if ended.new => kept.discard_apart(),
                    Some(kept) => self.doc.refresh_kept(kept),
                    None => {}
                }
                self.message = Some(self.reason("editor.save_failed", &ended.name, e));
                false
            }
        }
    }
}
