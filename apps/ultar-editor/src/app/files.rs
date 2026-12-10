//! Opening, choosing and saving the document of the editor window (moved unchanged out of `app.rs`).

use super::*;

impl Editor {
    /// Ctrl+O: unsaved changes are asked about first (as for a new document); otherwise
    /// the window asks the person for a file.
    pub(super) fn ask_open(&mut self) -> Result<(), UiError> {
        if self.doc.dirty() {
            self.ask = Some(Ask::Unsaved(Then::Open));
            return self.rebuild();
        }
        self.out.push(Out::PickOpen);
        Ok(())
    }

    /// Goes on with what the person asked for once the document is saved.
    fn go_on(&mut self, then: Then) -> Result<(), UiError> {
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
        match self.doc.save_into(file, name) {
            Ok(()) => {
                self.message = Some(Label::key_with("editor.saved", &[("name", name)]));
                let title = self.title();
                self.out.push(Out::Title(title));
            }
            Err(e) => self.message = Some(self.reason("editor.save_failed", name, e)),
        }
        self.rebuild()
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        self.open_failed(DocError::Denied)
    }

    pub(super) fn new_doc(&mut self) -> Result<(), UiError> {
        if self.doc.dirty() {
            self.ask = Some(Ask::Unsaved(Then::New));
            return self.rebuild();
        }
        self.reset_doc()
    }

    pub(super) fn reset_doc(&mut self) -> Result<(), UiError> {
        self.doc = Doc::new();
        self.view.first = 0;
        self.message = None;
        let title = self.title();
        self.out.push(Out::Title(title));
        self.rebuild()
    }

    pub(super) fn save(&mut self, then: Then) -> Result<(), UiError> {
        if !self.doc.has_place() {
            self.ask = Some(Ask::Name(then));
            return self.rebuild();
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
