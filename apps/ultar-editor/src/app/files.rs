//! Opening, choosing and saving the document of the editor window. Before saving over its
//! file the editor looks whether another program wrote it in the meantime
//! ([`Doc::changed_outside`]); then it asks instead of overwriting silently.

use super::*;
use ultar_pick::Next;

impl Editor {
    /// Ctrl+O: the window asks the person for a file; it opens in a tab of its own, so nothing
    /// that is unsaved here has to be asked about.
    pub(super) fn ask_open(&mut self) -> Result<(), UiError> {
        if self.room()? {
            self.out.push(Out::PickOpen);
        }
        Ok(())
    }

    /// Goes on with what the person asked for once the document is saved.
    pub(super) fn go_on(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Stay => Ok(()),
            Then::CloseTab => self.drop_shown(),
            Then::Close => self.close_on(),
        }
    }

    /// "Don't save" in the question about unsaved changes: they are given up.
    pub(super) fn discarded(&mut self, then: Then) -> Result<(), UiError> {
        match then {
            Then::Stay => self.rebuild(),
            Then::CloseTab => self.drop_shown(),
            Then::Close => self.give_up(),
        }
    }

    /// The file the person chose in the picker to edit, handed over open: later saves go
    /// into it. One that is open already is shown, not opened twice.
    pub fn picked_open(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        match Doc::open_from(file, name) {
            Ok(doc) => match self.tab_with(&doc) {
                Some(tab) => self.show_tab(tab),
                None => {
                    self.add_doc(doc)?;
                    self.doc.look_for_place(&self.areas);
                    Ok(())
                }
            },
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
                self.titled()?;
                self.status()?;
                self.go_on(then)
            }
            Err(e) => {
                self.stay();
                self.say(self.reason("editor.save_failed", &name, e))
            }
        }
    }

    /// The name of the document: its file's, or the one a new document gets.
    pub fn document_name(&self) -> String {
        let new = || format!("{}.txt", self.ui.translator().t("editor.untitled"));
        self.doc.name().unwrap_or_else(new)
    }

    /// What a save would write now, and under which name: it goes to another device as a draft
    /// when the person continues there before saving here.
    pub fn draft(&self) -> Option<(String, Vec<u8>)> {
        Some((self.document_name(), self.doc.buffer.to_bytes()))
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
                self.titled()?;
                self.rebuild()?;
                self.go_on(then)
            }
            Err(e) => {
                self.stay();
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
                self.titled()?;
                self.rebuild()?;
                self.go_on(then)
            }
            Err(e) => {
                self.stay();
                self.message = Some(self.reason("editor.save_failed", &name, e));
                self.rebuild()
            }
        }
    }
}
