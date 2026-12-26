//! Text on paper (OFFEN-PLAN 5.2b and 5.7). "Read text" in the document tab reads the sheet the
//! camera shows and offers what stands on it to be copied (`app_still.rs`). The pages of a
//! document are read beside the window as they come in, and their words go into the file as text
//! nobody sees: it can be searched and copied everywhere. All of it happens on this device.

use crate::app::{CameraApp, Mode, Notice};
use crate::app_still::Sheet;
use crate::frame::Frame;
use crate::pdf::{self, Page};
use crate::store;
use std::sync::Arc;
use std::time::Instant;
use ultar_textscan::{Reader, Scan, Shot};
use ultar_ui::ui::UiError;

/// The document that is being scanned.
#[derive(Default)]
pub(crate) struct Document {
    pub(crate) pages: Vec<Page>,
    /// Reads one page after the other; the one it reads now.
    scan: Scan,
    at: Option<usize>,
    /// "Save as PDF" was pressed while pages were still being read: the second of the file's
    /// name (since 1970).
    pub(crate) waiting: Option<u64>,
    pub(crate) sheet: Sheet,
}

impl Document {
    /// Whether nothing more is to be read before the file is written.
    fn read(&self) -> bool {
        !self.scan.can() || self.pages.iter().all(|p| p.text.is_some())
    }

    /// Keeps the text of the page that was read, and has the next one read.
    fn go_on(&mut self) {
        if self.scan.poll() {
            let page = self.at.take().and_then(|i| self.pages.get_mut(i));
            if let Some(page) = page {
                // could it not be read, the page goes into the file as a picture alone
                page.text = Some(self.scan.lines().to_vec());
            }
        }
        // the sheet the person waits for goes first
        let free = self.scan.can() && self.at.is_none() && !self.sheet.scan.reading();
        let next = self.pages.iter().position(|p| p.text.is_none());
        let Some(at) = next.filter(|_| free) else {
            return;
        };
        self.at = Some(at);
        let jpeg = self.pages[at].jpeg.clone();
        self.scan.start(move || Frame::from_jpeg(&jpeg).map(shot));
    }

    /// The pages are saved or discarded.
    pub(crate) fn clear(&mut self) {
        self.pages.clear();
        self.scan.stop();
        self.at = None;
        self.waiting = None;
    }
}

pub(crate) fn shot(frame: Frame) -> Shot {
    let Frame { w, h, rgb } = frame;
    Shot::new(w, h, rgb)
}

impl CameraApp {
    /// Text is read by `reader` (the text recognition of this device).
    pub fn with_text(mut self, reader: Arc<Reader>) -> Self {
        self.doc.scan.set_reader(Some(Arc::clone(&reader)));
        self.doc.sheet.scan.set_reader(Some(reader));
        self
    }

    /// Whether there is something to read the text of.
    pub(crate) fn can_read(&self) -> bool {
        self.mode == Mode::Document && self.fault.is_none() && self.doc.scan.can()
    }

    /// Whether the document waits for the text of its pages, to be written then.
    pub(crate) fn waits(&self) -> bool {
        self.doc.waiting.is_some()
    }

    /// What was read meanwhile: the text of the sheet is shown, that of a page is kept, and a
    /// document that waited for the last of them is written.
    pub(crate) fn text_came(&mut self) -> Result<(), UiError> {
        if self.doc.sheet.poll() {
            self.rebuild()?;
        }
        self.doc.go_on();
        match self.doc.waiting {
            Some(wall) if self.doc.read() => self.write_document(wall),
            _ => Ok(()),
        }
    }

    /// "Save as PDF": the scanned pages in one file. While pages are still being read the
    /// document waits for them; pressed again it is written without the text that is missing.
    pub fn finish(&mut self, wall: u64) -> Result<(), UiError> {
        if self.waits() || self.doc.read() {
            return self.write_document(wall);
        }
        self.doc.waiting = Some(wall);
        self.say(Notice::Reading)
    }

    /// Writes the pages into one PDF; the document starts empty again when it is saved.
    fn write_document(&mut self, wall: u64) -> Result<(), UiError> {
        self.doc.waiting = None;
        let Some(file) = pdf::write(&self.doc.pages) else {
            return Ok(());
        };
        let stem = format!("Scan_{}", store::stamp(store::local(wall)));
        let notice = Self::keep(self.places.scans.as_deref(), &stem, "pdf", &file);
        if matches!(notice, Notice::Saved(_)) {
            self.doc.clear();
        }
        self.say(notice)
    }

    /// The window closes: a running recording is completed, and a document that was to be saved
    /// is written with the text there is.
    pub fn leave(&mut self, now: Instant) -> Result<(), UiError> {
        self.stop_recording(now)?;
        match self.doc.waiting {
            Some(wall) => self.write_document(wall),
            None => Ok(()),
        }
    }
}
