//! The system picker: the person chooses the workbook or the place in the Files window, the app
//! gets the file open, without a path.

use crate::app::{SheetApp, State};
use crate::ask::Picking;
use crate::file::{self, DocError};
use crate::recover::Recovery;
use ultar_ui::ui::UiError;

/// A workbook of the system picker that was read on its thread.
pub(crate) struct ReadPick {
    file: ultar_pick::Kept,
    name: String,
    seen: Option<ultar_office::stamp::Stamp>,
    result: Result<file::Opened, DocError>,
}

impl SheetApp {
    /// Says whether the window has a system picker: with one, "open" and "save as" ask the
    /// person in the Files window and the app gets the file open, without a path.
    pub fn set_picker(&mut self, available: bool) {
        self.waiting.picker = available;
    }

    /// The picker handed over the workbook the person chose to edit, open: it is read on a
    /// thread of its own ([`SheetApp::take_picked`] takes the result), and saving goes into
    /// this same file.
    pub fn picked_open(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        if self.waiting.picking.take() != Some(Picking::Open) {
            return Ok(());
        }
        let (file, name) = (file.into(), name.to_owned());
        let shown = name.clone();
        let (done, reading) = std::sync::mpsc::channel();
        let read = move || {
            // taken before reading: a write in between is asked about, never lost
            let seen = ultar_office::stamp::Stamp::of_file(file.file());
            let result = file::read_from(&mut file.file(), &name);
            let _ = done.send(ReadPick {
                file,
                name,
                seen,
                result,
            });
        };
        let thread = std::thread::Builder::new().name("sheet-read".into());
        if thread.spawn(read).is_err() {
            self.waiting.picking = Some(Picking::Open);
            return self.pick_failed();
        }
        self.waiting.reading = Some(reading);
        self.loading(&shown)
    }

    /// Shows the workbook of the picker once it has been read.
    pub fn take_picked(&mut self) -> Result<(), UiError> {
        let reading = self.waiting.reading.as_ref();
        let Some(read) = reading.and_then(|r| r.try_recv().ok()) else {
            return Ok(());
        };
        self.waiting.reading = None;
        match read.result {
            Ok(opened) => {
                let mut book = crate::book::Book::of(opened.book, None, opened.format);
                book.keep(read.file, &read.name);
                book.stamp = read.seen;
                self.waiting.saves.forget();
                self.upkeep.recovery.clear();
                self.core = crate::core::Core::new(book);
                self.waiting.spell.set_skipped(Vec::new());
                self.upkeep.recovery = Recovery::new(&self.recovery_path(), None);
                self.core.book.lossy = opened.lossy;
                self.state = State::Ready;
                self.ask = None;
                self.warn_lossy();
                self.warn_beyond();
            }
            Err(DocError::TooBig) => self.state = State::TooBig,
            Err(e) => self.state = State::Damaged(e),
        }
        self.upkeep.title_version = u64::MAX;
        self.rebuild()
    }

    /// The picker handed over the new file the launcher made where the person chose: the
    /// workbook is saved into it and lives there from now on.
    pub fn picked_save(
        &mut self,
        file: impl Into<ultar_pick::Kept>,
        name: &str,
    ) -> Result<(), UiError> {
        let Some(Picking::Save(then)) = self.waiting.picking.take() else {
            return Ok(());
        };
        self.finish_edit();
        self.save_new(ultar_pick::Next {
            kept: file.into(),
            name: name.to_owned(),
            then,
        })
    }

    /// The picker handed nothing over though it was asked (no bus, no right).
    pub fn pick_failed(&mut self) -> Result<(), UiError> {
        if self.waiting.picking.take().is_some() {
            self.core.say("sheet.reason.denied");
        }
        self.refresh()
    }
}
