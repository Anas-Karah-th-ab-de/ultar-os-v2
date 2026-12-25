//! Saving into a file that was handed over open: on a thread of its own, so a launcher or a
//! storage that takes its time never freezes the window (`docs/archiv/integration/file-picker.md`).
//! Until the save has ended the document counts as unsaved (the dot on its tab, the recovery
//! copy); what is typed meanwhile stays unsaved and is never lost. A save goes on when its
//! document is no longer the one that is shown.

use super::*;
use ultar_pick::{Ended, Next, Saves};

/// The save under way, and what waits for the picker.
#[derive(Default)]
pub(super) struct Flow {
    /// What follows when the picker hands over the file a copy is saved into.
    pub(super) pick_then: Option<Then>,
    pub(super) saves: Saves<Then>,
    /// The state of the text the person gives up when the window closes.
    pub(super) given_up: Option<u64>,
}

/// Saves `doc` as it is now into `to`; `new`: the document lives there from then on.
fn start(doc: &Doc, flow: &mut Flow, to: Next<Then>, new: bool) {
    flow.saves
        .start(to, doc.buffer.to_bytes(), doc.revision(), new);
}

/// Saves `doc` once more into the file it lives in.
fn once_more(doc: &Doc, flow: &mut Flow, then: Then) -> Result<(), DocError> {
    let name = doc.name().unwrap_or_default();
    let kept = doc.kept_twin()?;
    start(doc, flow, Next { kept, name, then }, false);
    Ok(())
}

/// The document follows the end of its save; the file's name, and why it failed.
fn settle(doc: &mut Doc, ended: Ended<Then>) -> (String, Result<(), DocError>) {
    let name = ended.name;
    match (ended.result, ended.kept) {
        (Ok(()), Some(kept)) => {
            if ended.new {
                doc.lives_in(kept, &name);
            } else {
                doc.refresh_kept(kept);
            }
            doc.landed(ended.revision);
            (name, Ok(()))
        }
        (result, kept) => {
            match kept {
                // the new file stays empty: the launcher removes it again
                Some(kept) if ended.new => kept.discard_apart(),
                Some(kept) => doc.refresh_kept(kept),
                None => {}
            }
            let why = result.err().map_or(DocError::Io, |e| DocError::of(&e));
            (name, Err(why))
        }
    }
}

impl Editor {
    /// Whether a save is under way (the window looks for its end more often).
    pub fn saving(&self) -> bool {
        let shelf = &self.shelf.tabs;
        self.flow.saves.running() || shelf.iter().any(|t| t.flow.saves.running())
    }

    /// The line about files being written that take their time or that the person waits for
    /// (also behind other tabs); it stands in the place of the last message.
    pub(super) fn saving_said(&self) -> Option<Label> {
        let shelf = self.shelf.tabs.iter().map(|t| &t.flow);
        let flows = std::iter::once(&self.flow).chain(shelf);
        let telling: Vec<_> = flows.filter_map(|f| f.saves.telling()).collect();
        let closing = telling.iter().any(|(_, then)| **then != Then::Stay);
        let (one, many) = match closing {
            true => ("editor.saving.close", "editor.saving.many.close"),
            false => ("editor.saving", "editor.saving.many"),
        };
        match telling.as_slice() {
            [] => None,
            [(name, _)] => Some(Label::key_with(one, &[("name", name)])),
            several => {
                let count = several.len().to_string();
                Some(Label::key_with(many, &[("count", &count)]))
            }
        }
    }

    /// Writes the status line anew when there is something else to tell about a save.
    fn tell_saving(&mut self) -> Result<(), UiError> {
        let shelf = self.shelf.tabs.iter_mut().map(|t| &mut t.flow);
        let flows = std::iter::once(&mut self.flow).chain(shelf);
        // every one is asked: each remembers what was told of it
        match flows.filter_map(|f| f.saves.told().then_some(())).count() {
            0 => Ok(()),
            _ => self.status(),
        }
    }

    /// Saves into the open file the document lives in, then goes on with `then`.
    pub(super) fn save_kept(&mut self, then: Then) -> Result<(), UiError> {
        match once_more(&self.doc, &mut self.flow, then) {
            // without a launcher it is done already
            Ok(()) => self.poll_save(),
            Err(e) => {
                let name = self.doc.name().unwrap_or_default();
                self.stay();
                self.say(self.reason("editor.save_failed", &name, e))
            }
        }
    }

    /// Saves into the new file the person chose; the document lives there from then on.
    pub(super) fn save_new(&mut self, next: Next<Then>) -> Result<(), UiError> {
        if self.flow.saves.running() {
            self.flow.saves.wait(next);
            return Ok(());
        }
        start(&self.doc, &mut self.flow, next, true);
        self.poll_save()
    }

    /// What the status line says about the end of a save; `false`: it failed.
    fn said(&mut self, (name, result): (String, Result<(), DocError>)) -> bool {
        self.message = Some(match result {
            Ok(()) => Label::key_with("editor.saved", &[("name", &name)]),
            Err(e) => {
                self.stay();
                self.reason("editor.save_failed", &name, e)
            }
        });
        result.is_ok()
    }

    /// Takes the ends of the saves under way, and goes on with what was asked. It builds the
    /// window anew, so it waits for the person's hand.
    pub fn poll_save(&mut self) -> Result<(), UiError> {
        if self.ui.is_busy() {
            return Ok(());
        }
        self.poll_shelved()?;
        self.tell_saving()?;
        let Some(ended) = self.flow.saves.ended() else {
            return Ok(());
        };
        let (mut then, again) = (ended.then, ended.again);
        let new = ended.new;
        let settled = settle(&mut self.doc, ended);
        let saved = self.said(settled);
        if saved && new {
            self.doc.look_for_place(&self.areas);
        }
        self.titled()?;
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
            start(&self.doc, &mut self.flow, next, true);
            return self.poll_save();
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

    /// The same for the documents that are not shown.
    fn poll_shelved(&mut self) -> Result<(), UiError> {
        let mut n = 0;
        while n < self.shelf.tabs.len() {
            let tab = &mut self.shelf.tabs[n];
            let Some(ended) = tab.flow.saves.ended() else {
                n += 1;
                continue;
            };
            let (then, again) = (ended.then, ended.again);
            let mut settled = settle(&mut tab.doc, ended);
            let dirty = tab.doc.dirty();
            if let Some(next) = tab.flow.saves.waited() {
                start(&tab.doc, &mut tab.flow, next, true);
            } else if settled.1.is_ok() && dirty && (again || then != Then::Stay) {
                settled.1 = once_more(&tab.doc, &mut tab.flow, then);
            }
            let saved = self.said(settled);
            if self.ask.is_some() {
                // the question stays as it is; closing goes on with its answer
                self.status()?;
                n += 1;
                continue;
            }
            if saved && !dirty && then == Then::CloseTab {
                self.drop_shelved(n)?;
                continue;
            }
            self.rebuild()?;
            if saved && !dirty && then == Then::Close {
                return self.go_on(then);
            }
            n += 1;
        }
        Ok(())
    }
}
