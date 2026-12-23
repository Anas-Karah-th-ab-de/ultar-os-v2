//! Saving into the workbook's own file, and what happens when another program wrote that file
//! since it was read or saved here: the window asks "overwrite, save a copy, or cancel"
//! ([`Ask::Outside`]) instead of overwriting silently. A copy of a file with a path goes
//! beside it under a free name (`name (2).xlsx`); a file that was handed over open has no
//! place beside it here, so the picker is asked where the copy goes.

use crate::app::{Out, SheetApp};
use crate::ask::{Ask, Picking, Then};
use crate::file::{self, DocError, Format};
use crate::recover::Recovery;
use std::path::PathBuf;
use ultar_office::stamp;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

impl crate::book::Book {
    /// `true` when another program wrote the file since it was read or last saved here
    /// (its time of change or its size differ, or it was replaced by another file).
    pub fn changed_outside(&self) -> bool {
        stamp::changed(self.stamp, self.file_stamp())
    }
}

impl SheetApp {
    /// Saves to the workbook's file (asks for a name when it has none, and asks first when
    /// another program changed the file), then does `then`.
    pub(crate) fn save(&mut self, then: Then) -> Result<(), UiError> {
        self.finish_edit();
        if self.core.book.changed_outside() {
            self.ask = Some(Ask::Outside(then));
            return self.rebuild();
        }
        self.save_over(then)
    }

    /// "Save as copy" after the question: the changed file stays as it is, the workbook
    /// lives in the copy from then on.
    pub(crate) fn save_copy(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.core.book.name().unwrap_or_default();
        let Some(path) = self.core.book.path.clone() else {
            self.waiting.picking = Some(Picking::Save(then));
            self.out.push(Out::PickSave(stamp::copy_name(&name, 2)));
            return self.rebuild();
        };
        let Some(copy) = stamp::copy_path(&path) else {
            self.say_failed(&name, DocError::BadName);
            return self.rebuild();
        };
        self.save_to(copy.clone(), then)?;
        if self.core.book.path.as_ref() == Some(&copy) && !self.core.book.dirty() {
            let shown = self.core.book.name().unwrap_or_default();
            let said = Label::key_with("sheet.outside.copied", &[("name", &shown)]);
            self.core.message = Some(said);
            self.rebuild()?;
        }
        Ok(())
    }

    /// Saves to the workbook's file as it is now (asks for a name when it has none), then
    /// does `then`; [`SheetApp::save`] asks first when another program changed the file.
    pub(crate) fn save_over(&mut self, then: Then) -> Result<(), UiError> {
        if self.core.book.is_read_only() {
            return self.ask_name(then);
        }
        if self.core.book.is_kept() {
            return self.save_kept(then);
        }
        let Some(path) = self.core.book.path.clone() else {
            return self.ask_name(then);
        };
        self.save_to(path, then)
    }

    /// Saves into the open file the workbook lives in (it was handed over by the picker).
    pub(crate) fn save_kept(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.core.book.name().unwrap_or_default();
        let format = self.format_for(std::path::Path::new(&name));
        let book = &mut self.core.book;
        let written =
            file::write_bytes(&book.wb, format, book.active).and_then(|(bytes, saved)| {
                let kept = book.save_kept(&bytes);
                kept.map(|()| saved).map_err(|e| DocError::of(&e))
            });
        match written {
            Ok(saved) => self.was_saved(&name, format, &saved, None, then)?,
            Err(e) => self.say_failed(&name, e),
        }
        self.rebuild()
    }

    /// The workbook was written as `format`: its state, the recovery copy (of the file at
    /// `path`, if it has one) and the message follow, then `then`.
    pub(crate) fn was_saved(
        &mut self,
        name: &str,
        format: Format,
        saved: &file::Saved,
        path: Option<&std::path::Path>,
        then: Then,
    ) -> Result<(), UiError> {
        self.core.book.format = match (format, saved.encoding_changed) {
            (Format::Csv { sep, eol, .. }, Some(enc)) => Format::Csv { enc, sep, eol },
            (f, _) => f,
        };
        self.core.book.mark_saved();
        self.core.book.stamp = self.core.book.file_stamp();
        self.upkeep.recovery.clear();
        self.upkeep.recovery = Recovery::new(&self.recovery_path(), path);
        let key = if saved.values_only {
            "sheet.saved_values"
        } else if saved.encoding_changed.is_some() {
            "sheet.saved_utf8"
        } else {
            "sheet.saved"
        };
        self.core.message = Some(Label::key_with(key, &[("name", name)]));
        self.upkeep.title_version = u64::MAX;
        self.after(then)
    }

    pub(crate) fn save_to(&mut self, path: PathBuf, then: Then) -> Result<(), UiError> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let format = self.format_for(&path);
        match file::save(&path, &self.core.book.wb, format, self.core.book.active) {
            Ok(saved) => {
                self.core.book.set_path(path.clone());
                self.was_saved(&name, format, &saved, Some(&path), then)?;
            }
            Err(e) => self.say_failed(&name, e),
        }
        self.rebuild()
    }
}
