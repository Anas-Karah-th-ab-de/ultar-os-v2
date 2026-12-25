//! Opening, choosing and saving the document of the editor window. Before saving over its
//! file the editor looks whether another program wrote it in the meantime
//! ([`Doc::changed_outside`]); then it asks instead of overwriting silently.

use super::*;
use ultar_pick::Next;

impl Editor {
    /// Ctrl+O: unsaved changes are asked about first (as for a new document); otherwise
    /// the window asks the person for a file.
    pub(super) fn ask_open(&mut self) -> Result<(), UiError> {
        if self.flow.saves.covers(self.doc.revision(), Then::Open) {
            return Ok(());
        }
        if self.doc.dirty() {
            self.ask = Some(Ask::Unsaved(Then::Open));
            return self.rebuild();
        }
        self.out.push(Out::PickOpen);
        Ok(())
    }

    /// Goes on with what the person asked for once the document is saved.
    pub(super) fn go_on(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Stay => {}
            Then::Close => self.out.push(Out::Close),
            Then::New => return self.reset_doc(),
            Then::Open => self.out.push(Out::PickOpen),
        }
        Ok(())
    }

    /// "Don't save" in the question about unsaved changes: closing and a new document
    /// give the changes up; for another file the picker is asked (the text stays until a
    /// file comes, so a cancelled picker loses nothing).
    pub(super) fn discarded(&mut self, then: Then) -> Result<(), UiError> {
        self.rebuild()?;
        if then == Then::New {
            self.doc.buffer.dirty = false;
        }
        self.go_on(then)
    }

    /// The file the person chose in the picker to edit, handed over open: later saves go
    /// into it.
    pub fn picked_open(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        match Doc::open_from(file, name) {
            Ok(doc) => {
                self.flow.saves.forget();
                self.recovery.clear();
                self.doc = doc;
                self.view.first = 0;
                self.message = None;
                let title = self.title();
                self.out.push(Out::Title(title));
                self.rebuild()
            }
            Err(e) => self.open_failed(e),
        }
    }

    /// The new file the launcher made where the person chose to save.
    pub fn picked_save(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        // `then`: a copy saved after the question about a change from outside
        let then = self.flow.pick_then.take().unwrap_or(Then::Stay);
        let next = Next {
            kept: file.into(),
            name: name.to_owned(),
            then,
        };
        self.save_new(next)
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        self.flow.pick_then = None;
        self.open_failed(DocError::Denied)
    }

    pub(super) fn new_doc(&mut self) -> Result<(), UiError> {
        if self.flow.saves.covers(self.doc.revision(), Then::New) {
            return Ok(());
        }
        if self.doc.dirty() {
            self.ask = Some(Ask::Unsaved(Then::New));
            return self.rebuild();
        }
        self.reset_doc()
    }

    pub(super) fn reset_doc(&mut self) -> Result<(), UiError> {
        self.flow.saves.forget();
        self.recovery.clear();
        self.doc = Doc::new();
        self.view.first = 0;
        self.message = None;
        let title = self.title();
        self.out.push(Out::Title(title));
        self.rebuild()
    }

    pub(super) fn save(&mut self, then: Then) -> Result<(), UiError> {
        if self.flow.saves.again(self.doc.revision(), then) {
            return Ok(());
        }
        if !self.doc.has_place() {
            self.ask = Some(Ask::Name(then));
            return self.rebuild();
        }
        if self.doc.changed_outside() {
            self.ask = Some(Ask::Outside(then));
            return self.rebuild();
        }
        self.save_over(then)
    }

    /// Saves into the document's file as it is now ("Overwrite" after the question about a
    /// change from outside).
    pub(super) fn save_over(&mut self, then: Then) -> Result<(), UiError> {
        if self.doc.path.is_none() {
            return self.save_kept(then);
        }
        let name = self.doc.name().unwrap_or_default();
        match self.doc.save() {
            Ok(()) => {
                self.message = Some(Label::key_with("editor.saved", &[("name", &name)]));
                let title = self.title();
                self.out.push(Out::Title(title));
                self.status()?;
                self.go_on(then)
            }
            Err(e) => {
                self.message = Some(self.reason("editor.save_failed", &name, e));
                self.status()
            }
        }
    }

    /// "Save as copy" after the question about a change from outside: beside the file under
    /// a free name (`name (2).txt`); a file that was handed over open has no place beside it
    /// here, so the picker is asked where the copy goes. The changed file stays as it is.
    pub(super) fn save_copy(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.doc.name().unwrap_or_default();
        if self.doc.path.is_none() {
            self.flow.pick_then = Some(then);
            let suggested = ultar_office::stamp::copy_name(&name, 2);
            self.out.push(Out::PickSave(suggested));
            return Ok(());
        }
        match self.doc.save_copy() {
            Ok(()) => {
                let copy = self.doc.name().unwrap_or_default();
                let said = Label::key_with("editor.outside.copied", &[("name", &copy)]);
                self.message = Some(said);
                let title = self.title();
                self.out.push(Out::Title(title));
                self.rebuild()?;
                self.go_on(then)
            }
            Err(e) => {
                self.message = Some(self.reason("editor.save_failed", &name, e));
                self.rebuild()
            }
        }
    }

    pub(super) fn save_named(&mut self, then: Then) -> Result<(), UiError> {
        let name = self
            .nodes
            .name_field
            .and_then(|f| self.ui.text(f).ok())
            .unwrap_or_default()
            .to_owned();
        let result = place::new_path(&name, &self.areas)
            .ok_or(DocError::BadName)
            .and_then(|p| self.doc.save_as(&p));
        self.ask = None;
        match result {
            Ok(()) => {
                let shown = self.doc.name().unwrap_or_default();
                self.message = Some(Label::key_with("editor.saved", &[("name", &shown)]));
                let title = self.title();
                self.out.push(Out::Title(title));
                self.rebuild()?;
                self.go_on(then)
            }
            Err(e) => {
                self.message = Some(self.reason("editor.save_failed", &name, e));
                self.rebuild()
            }
        }
    }
}
