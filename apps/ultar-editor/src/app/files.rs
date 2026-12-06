//! Opening, choosing and saving the document of the editor window (moved unchanged out of `app.rs`).

use super::*;

impl Editor {
    /// Ctrl+O: unsaved changes are asked about first (as for a new document); otherwise
    /// the window asks the person for a file.
    pub(super) fn ask_open(&mut self) -> Result<(), UiError> {
        if self.doc.dirty() {
            self.ask = Some(Ask::Unsaved { then_close: false });
            return self.rebuild();
        }
        self.out.push(Out::PickOpen);
        Ok(())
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
            self.ask = Some(Ask::Unsaved { then_close: false });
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

    pub(super) fn save(&mut self, then_close: bool) -> Result<(), UiError> {
        if !self.doc.has_place() {
            self.ask = Some(Ask::Name { then_close });
            return self.rebuild();
        }
        let name = self.doc.name().unwrap_or_default();
        match self.doc.save() {
            Ok(()) => {
                self.message = Some(Label::key_with("editor.saved", &[("name", &name)]));
                let title = self.title();
                self.out.push(Out::Title(title));
                if then_close {
                    self.out.push(Out::Close);
                }
            }
            Err(e) => self.message = Some(self.reason("editor.save_failed", &name, e)),
        }
        self.status()
    }

    pub(super) fn save_named(&mut self, then_close: bool) -> Result<(), UiError> {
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
                if then_close {
                    self.out.push(Out::Close);
                }
            }
            Err(e) => self.message = Some(self.reason("editor.save_failed", &name, e)),
        }
        self.rebuild()
    }
}
