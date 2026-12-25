//! Saving into the workbook's own file, and what happens when another program wrote that file
//! since it was read or saved here: the window asks "overwrite, save a copy, or cancel"
//! ([`Ask::Outside`]) instead of overwriting silently. A copy of a file with a path goes
//! beside it under a free name (`name (2).xlsx`); a file that was handed over open has no
//! place beside it here, so the picker is asked where the copy goes.
//!
//! Into a file that was handed over, and wherever it is large, the workbook is saved on a thread
//! of its own ([`ultar_pick::Saves`]): neither a launcher or a storage that takes its time nor
//! millions of cells freeze the window. Until the save has ended the workbook counts as unsaved,
//! and what is entered meanwhile stays unsaved.

use crate::app::{Out, SheetApp};
use crate::ask::{Ask, Picking, Then};
use crate::file::{self, DocError, Format};
use crate::recover::Recovery;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use ultar_office::{replace, stamp};
use ultar_pick::{Ended, Make, Next};
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Label;

/// Cells up to which a workbook with a path here is saved at once: that is over before the person
/// waits for the answer to a key.
const AT_ONCE: usize = 20_000;

/// How a save under way stores the workbook.
pub(crate) struct Storing {
    format: Format,
    /// Where, when the workbook has a path here.
    path: Option<PathBuf>,
    /// What it does besides, once the bytes are made.
    how: Receiver<file::Saved>,
}

impl crate::book::Book {
    /// Makes the file's bytes from the workbook as it is now, on the thread that asks for them.
    fn made(&self, format: Format) -> (Make, Receiver<file::Saved>) {
        let (wb, active) = (self.wb.clone(), self.active);
        let (tell, how) = channel();
        let make = move || {
            let (bytes, saved) = file::write_bytes(&wb, format, active)?;
            let _ = tell.send(saved);
            Ok(bytes)
        };
        (Box::new(make), how)
    }

    /// Whether the workbook takes its time to be written.
    fn is_large(&self) -> bool {
        let cells = self.wb.sheets.iter().map(|s| s.cells.len());
        cells.sum::<usize>() > AT_ONCE
    }

    /// `true` when another program wrote the file since it was read or last saved here
    /// (its time of change or its size differ, or it was replaced by another file).
    pub fn changed_outside(&self) -> bool {
        stamp::changed(self.stamp, self.file_stamp())
    }

    /// Whether saving asks for a new file: this one was handed over for reading only, or it is
    /// a kind this app does not write (`.xlsm`), or – handed over open – it holds parts a save
    /// would lose, and there is no place beside it here for a copy of the original.
    pub(crate) fn needs_new_file(&self) -> bool {
        let written = self.name().is_none_or(|name| file::storable(&name));
        self.is_read_only() || !written || (self.is_kept() && !self.lossy.is_empty())
    }

    /// The workbook was written as `format`; the next save writes it the same way.
    fn stored(&mut self, format: Format, saved: &file::Saved) {
        self.format = match (format, saved.encoding_changed) {
            (Format::Csv { sep, eol, .. }, Some(enc)) => Format::Csv { enc, sep, eol },
            (f, _) => f,
        };
        // the file is this app's own now
        self.lossy.clear();
    }
}

impl SheetApp {
    /// The name "save as" starts with: the workbook's, with an ending this app writes.
    pub(crate) fn suggested_name(&self) -> String {
        match self.core.book.name() {
            Some(name) if file::storable(&name) => name,
            Some(name) => {
                let stem = name
                    .rsplit_once('.')
                    .map_or(name.as_str(), |(stem, _)| stem);
                format!("{stem}.xlsx")
            }
            None => format!("{}.xlsx", self.t("sheet.untitled")),
        }
    }

    /// Saves to the workbook's file (asks for a name when it has none, and asks first when
    /// another program changed the file), then does `then`.
    pub(crate) fn save(&mut self, then: Then) -> Result<(), UiError> {
        self.finish_edit();
        if (self.waiting.saves).again(self.core.book.version, then.clone()) {
            return Ok(());
        }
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
            let said = Label::key_seen("sheet.outside.copied", &[("name", &shown)]);
            self.core.message = Some(said);
            self.rebuild()?;
        }
        Ok(())
    }

    /// Saves to the workbook's file as it is now (asks for a name when it has none), then
    /// does `then`; [`SheetApp::save`] asks first when another program changed the file.
    pub(crate) fn save_over(&mut self, then: Then) -> Result<(), UiError> {
        if self.core.book.needs_new_file() {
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
        self.core.book.stored(format, saved);
        self.core.book.mark_saved();
        self.core.book.stamp = self.core.book.file_stamp();
        self.upkeep.recovery.clear();
        self.upkeep.recovery = Recovery::new(&self.recovery_path(), path);
        self.say_saved(name, saved);
        self.after(then)
    }

    fn say_saved(&mut self, name: &str, saved: &file::Saved) {
        let key = if saved.values_only {
            "sheet.saved_values"
        } else if saved.encoding_changed.is_some() {
            "sheet.saved_utf8"
        } else {
            "sheet.saved"
        };
        self.core.message = Some(Label::key_seen(key, &[("name", name)]));
        self.upkeep.title_version = u64::MAX;
    }

    pub(crate) fn save_to(&mut self, path: PathBuf, then: Then) -> Result<(), UiError> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let format = self.format_for(&path);
        let book = &self.core.book;
        // over a file with parts this app loses: the original stays beside it
        let loses = !book.lossy.is_empty() && book.path.as_ref() == Some(&path);
        if book.is_large() {
            return self.save_large(path, (name, then), format, loses);
        }
        let kept = if loses {
            file::keep_original(&path)
        } else {
            Ok(())
        };
        let saved = kept.and_then(|()| file::save(&path, &book.wb, format, book.active));
        match saved {
            Ok(saved) => {
                self.core.book.set_path(path.clone());
                self.was_saved(&name, format, &saved, Some(&path), then)?;
            }
            Err(e) => self.say_failed(&name, e),
        }
        self.rebuild()
    }
}

/// Saving on a thread of its own.
impl SheetApp {
    /// Whether a save is under way (the window looks for its end more often).
    pub fn saving(&self) -> bool {
        self.waiting.saves.running()
    }

    /// The line about a save that takes its time or that the person waits for; it stands in the
    /// place of the last message.
    pub(crate) fn saving_said(&self) -> Option<Label> {
        let (name, then) = self.waiting.saves.telling()?;
        let key = match then {
            Then::Close => "sheet.saving.close",
            _ => "sheet.saving",
        };
        Some(Label::key_seen(key, &[("name", name)]))
    }

    /// Whether a save under way holds the workbook as it is: then `then` follows it.
    pub(crate) fn covered(&mut self, then: Then) -> bool {
        self.waiting.saves.covers(self.core.book.version, then)
    }

    /// Saves into the open file the workbook lives in (it was handed over by the picker).
    pub(crate) fn save_kept(&mut self, then: Then) -> Result<(), UiError> {
        let name = self.core.book.name().unwrap_or_default();
        match self.core.book.kept_twin() {
            Ok(kept) => self.start_save(Next { kept, name, then }, false),
            Err(e) => {
                self.say_failed(&name, DocError::of(&e));
                self.rebuild()
            }
        }
    }

    /// Saves into the new file the person chose; the workbook lives there from then on.
    pub(crate) fn save_new(&mut self, next: Next<Then>) -> Result<(), UiError> {
        if self.saving() {
            self.waiting.saves.wait(next);
            return Ok(());
        }
        if !file::storable(&next.name) {
            // not a name this app writes: the new file does not stay behind empty
            self.say_failed(&next.name, DocError::BadName);
            next.kept.discard_apart();
            return self.rebuild();
        }
        self.start_save(next, true)
    }

    fn start_save(&mut self, to: Next<Then>, new: bool) -> Result<(), UiError> {
        let format = self.format_for(std::path::Path::new(&to.name));
        let book = &self.core.book;
        let (make, how) = book.made(format);
        self.waiting.saves.start_made(to, make, book.version, new);
        self.waiting.storing = Some(Storing {
            format,
            path: None,
            how,
        });
        // without a launcher it is done already
        self.poll_save()
    }

    /// [`SheetApp::save_to`] for a large workbook; `loses`: the original stays beside the file.
    fn save_large(
        &mut self,
        path: PathBuf,
        called: (String, Then),
        format: Format,
        loses: bool,
    ) -> Result<(), UiError> {
        let book = &self.core.book;
        let (make, how) = book.made(format);
        let to = path.clone();
        let write = move || {
            if loses {
                file::keep_original(&to)?;
            }
            replace::replace(&to, &make()?)
        };
        self.waiting.saves.start_own(called, book.version, write);
        self.waiting.storing = Some(Storing {
            format,
            path: Some(path),
            how,
        });
        self.rebuild()
    }

    /// Takes the end of the save under way, if it has ended, and goes on with what was asked. It
    /// builds the window anew, so it waits for the person's hand.
    pub fn poll_save(&mut self) -> Result<(), UiError> {
        if self.ui.is_busy() {
            return Ok(());
        }
        if self.waiting.saves.told() {
            self.sync_bars()?;
        }
        let Some(ended) = self.waiting.saves.ended() else {
            return Ok(());
        };
        let (mut then, again) = (ended.then.clone(), ended.again);
        let saved = self.save_ended(ended);
        match &self.ask {
            // what is asked about is saved now: on with what the person wanted
            Some(Ask::Unsaved(wanted)) if !self.core.book.dirty() => {
                then = wanted.clone();
                self.ask = None;
                self.rebuild()?;
            }
            // another question keeps what was typed into it
            Some(_) => self.refresh()?,
            None => self.rebuild()?,
        }
        if let Some(next) = self.waiting.saves.waited() {
            return self.save_new(next);
        }
        if saved && !self.core.book.dirty() && then != Then::Nothing {
            self.after(then)?;
            return self.rebuild();
        }
        if saved && self.core.book.dirty() && (again || then != Then::Nothing) {
            // changed since: what was asked for holds for the workbook as it is now
            return self.save(then);
        }
        Ok(())
    }

    /// The workbook and the message follow the save; `false`: it failed.
    fn save_ended(&mut self, ended: Ended<Then>) -> bool {
        let storing = self.waiting.storing.take();
        let stored = storing.and_then(|s| Some((s.how.try_recv().ok()?, s.format, s.path)));
        match (ended.result, ended.kept, stored) {
            (Ok(()), kept, Some((saved, format, path))) => {
                if let Some(kept) = kept {
                    self.core.book.keep(kept, &ended.name);
                }
                if let Some(path) = &path {
                    self.core.book.set_path(path.clone());
                }
                self.core.book.stored(format, &saved);
                self.core.book.stamp = self.core.book.file_stamp();
                if self.core.book.version == ended.revision {
                    self.core.book.mark_saved();
                    self.upkeep.recovery.clear();
                    self.upkeep.recovery = Recovery::new(&self.recovery_path(), path.as_deref());
                }
                self.say_saved(&ended.name, &saved);
                true
            }
            (result, kept, _) => {
                match kept {
                    // the new file stays empty: the launcher removes it again
                    Some(kept) if ended.new => kept.discard_apart(),
                    Some(kept) => {
                        // another file than before (the launcher's answer was lost after it
                        // moved the copy) is this workbook's own, not a change from outside
                        let book = &mut self.core.book;
                        let moved = book.shared_key() != kept.key();
                        book.keep(kept, &ended.name);
                        if moved {
                            book.stamp = book.file_stamp();
                        }
                    }
                    None => {}
                }
                let e = result.err().map_or(DocError::Io, |e| DocError::of(&e));
                self.say_failed(&ended.name, e);
                false
            }
        }
    }
}
