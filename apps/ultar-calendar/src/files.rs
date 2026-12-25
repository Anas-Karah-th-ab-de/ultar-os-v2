//! The files around the window: a calendar file is read – the one Files opened the window with,
//! or one the person chose – and one is written where the person wants it. Asking and writing
//! happen on threads of their own; the window never waits for them.

use crate::app::{CalendarApp, Effect};
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use ultar_ical::read::MAX_FILE;
use ultar_pick::{read_bounded, save_start, Kept, Picked, Picker, Purpose};
use ultar_place::{open_file, open_folder, place_of};
use ultar_ui::ui::UiError;

/// Where files come from and go to.
pub struct Files {
    /// Where the cell binds the person's places.
    areas: PathBuf,
    picker: Picker,
    /// What is to be written into the file the person chooses.
    text: Option<String>,
    done: Sender<bool>,
    written: Receiver<bool>,
}

/// What stands in `file`; `None`: too large, or not to be read.
fn content(mut file: File) -> Option<Vec<u8>> {
    read_bounded(&mut file, MAX_FILE as u64).ok().flatten()
}

impl Files {
    /// Files below `areas`, and those the person chooses with `picker`.
    pub fn new(areas: PathBuf, picker: Picker) -> Files {
        let (done, written) = channel();
        Files {
            areas,
            picker,
            text: None,
            done,
            written,
        }
    }

    /// An address the window is opened with: an event (`calendar://event/<id>`) or a file.
    pub fn open(&self, app: &mut CalendarApp, uri: &str) -> Result<(), UiError> {
        let Some(place) = place_of(uri) else {
            app.open(uri);
            return Ok(());
        };
        let folder = open_folder(&self.areas, &place.folder);
        let file = folder.and_then(|folder| open_file(&folder, &place.name));
        app.file(&place.name, file.ok().and_then(content).as_deref())
    }

    /// Does what the window asks for; `true`: it closes.
    pub fn work(&mut self, app: &mut CalendarApp) -> Result<bool, UiError> {
        let mut closes = false;
        for effect in app.effects() {
            match effect {
                Effect::Choose => self.picker.ask(Purpose::File, String::new()),
                Effect::Save(name, text) => {
                    self.text = Some(text);
                    self.picker.ask(Purpose::Save, save_start(&name));
                }
                Effect::Close => closes = true,
            }
        }
        if app.ui.is_busy() {
            return Ok(closes);
        }
        while let Some(picked) = self.picker.take() {
            match picked {
                Picked::Open(kept, name) => {
                    app.file(&name, content(kept.into_file()).as_deref())?;
                }
                Picked::Save(kept, _) => self.write(kept),
                Picked::Failed if self.text.take().is_some() => app.saved(false)?,
                Picked::Failed => app.file("", None)?,
            }
        }
        while let Ok(done) = self.written.try_recv() {
            app.saved(done)?;
        }
        Ok(closes)
    }

    /// Writes the text into the new file; one that could not be written goes again.
    fn write(&mut self, mut kept: Kept) {
        let (text, done) = (self.text.take().unwrap_or_default(), self.done.clone());
        let work = move || {
            let written = kept.save(text.as_bytes()).is_ok();
            if !written {
                kept.discard();
            }
            let _ = done.send(written);
        };
        let thread = std::thread::Builder::new().name("calendar-save".into());
        if thread.spawn(work).is_err() {
            let _ = self.done.send(false);
        }
    }
}
