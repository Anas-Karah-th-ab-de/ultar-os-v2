//! Files the person chooses (part of [`crate::app::ImagesApp`]): "Open…" (Ctrl+O) hands over
//! a picture through the system's picker – it is shown at once, and when it lies among the
//! places the app has itself, the other pictures of its folder follow –, and "Save as…"
//! (Ctrl+S) puts the cut or turned picture into a new file. The app itself can only look at
//! the person's folders; the picture it was made from stays as it is.

use crate::app::{ImagesApp, Shown};
use crate::app_leave::Then;
use crate::load::What;
use crate::{change, place, save};
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;
use ultar_i18n::Arg;
use ultar_pick::{Kept, Next, Picked, Picker, Purpose, Saves, TELL_AFTER};
use ultar_place::locate::{self, Search};
use ultar_place::Place;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Toast, Tone};

/// Id of the toast about saving.
const TOAST: u32 = 3;
/// The area of the person's pictures.
const PICTURES: &str = "media-pictures";

/// The new file and the bytes that go into it (`None`: they could not be made).
type Coded = (Kept, String, Option<Vec<u8>>);

/// What the window keeps for the person's files.
#[derive(Default)]
pub(crate) struct Files {
    pub picker: Option<Picker>,
    /// Where the chosen or new file lies.
    pub search: Option<Search>,
    /// The picture being written as a file's bytes, and the number of its cut.
    coding: Option<(u64, Receiver<Coded>)>,
    saves: Saves<Then>,
    /// Since when a file is written and its name, until the person was told of it.
    writing: Option<(Instant, String)>,
    /// What follows the save that was asked for.
    then: Then,
}

impl ImagesApp {
    /// The system's picker (`None`: no bus; "Open…" and "Save as…" are not offered).
    pub fn set_picker(&mut self, picker: Option<Picker>) -> Result<(), UiError> {
        self.tools.files.picker = picker;
        self.rebuild()
    }

    /// The system's picker can be asked.
    pub(crate) fn can_pick(&self) -> bool {
        let picker = self.tools.files.picker.as_ref();
        picker.is_some_and(Picker::available)
    }

    /// The folder of the picture shown as an address, with `name` in it; the person's
    /// pictures when it has none.
    fn beside(&self, name: &str) -> String {
        let folder = self.folder.place.as_ref().map(|p| &p.folder);
        let folder = folder.filter(|f| !f.is_empty());
        match folder {
            Some(f) => place::uri_of(f.iter().map(String::as_str).chain([name])),
            None => place::uri_of([PICTURES, name]),
        }
    }

    /// "Open…": the picker, in the folder of the picture shown.
    pub(crate) fn ask_picture(&mut self) {
        let start = self.beside("");
        if let Some(picker) = &self.tools.files.picker {
            picker.ask(Purpose::File, start);
        }
    }

    /// "Save as…": asks for the new file; `then` follows once it is saved.
    pub(crate) fn ask_save(&mut self, then: Then) {
        let tr = self.ui.translator();
        let marked = |stem: &str| tr.t_args("images.save.name", &[("name", Arg::Str(stem))]);
        let start = self.beside(&save::suggested(self.name(), marked));
        self.tools.files.then = then;
        if let Some(picker) = &self.tools.files.picker {
            picker.ask(Purpose::Save, start);
        }
    }

    /// Shows `file`, which the person chose, called `name`; its folder is looked for
    /// meanwhile.
    pub fn open_handed(&mut self, file: File, name: &str) -> Result<(), UiError> {
        let search = Search::start(&file, name, &self.folder.areas);
        self.folder.siblings = vec![name.to_owned()];
        let place = Place {
            folder: Vec::new(),
            name: name.to_owned(),
        };
        self.start_reading(place, What::Open(file));
        self.tools.files.search = Some(search);
        self.rebuild()
    }

    /// Takes what the picker, the search and the saving brought; `true` when the window
    /// changed.
    pub(crate) fn poll_files(&mut self) -> Result<bool, UiError> {
        let picked = self.tools.files.picker.as_ref().and_then(Picker::take);
        let mut changed = picked.is_some();
        match picked {
            Some(Picked::Open(kept, name)) => self.open_handed(kept.into_file(), &name)?,
            Some(Picked::Save(kept, name)) => self.picked_save(kept, &name),
            Some(Picked::Failed) => {
                self.tools.files.then = Then::Stay;
                self.toast(Tone::Danger, Label::key("images.pick_failed"))?;
            }
            None => {}
        }
        changed |= self.take_place()?;
        changed |= self.take_coded()?;
        changed |= self.take_saved()?;
        changed |= self.tell_saving()?;
        Ok(changed)
    }

    /// Says once that the picture is being saved, when that takes its time.
    fn tell_saving(&mut self) -> Result<bool, UiError> {
        let slow = |(since, _): &mut (Instant, String)| since.elapsed() >= TELL_AFTER;
        let Some((_, name)) = self.tools.files.writing.take_if(slow) else {
            return Ok(false);
        };
        self.toast(
            Tone::Info,
            Label::key_seen("images.saving", &[("name", &name)]),
        )?;
        Ok(true)
    }

    fn toast(&mut self, tone: Tone, label: Label) -> Result<(), UiError> {
        self.ui.show_toast(Toast::new(TOAST, tone, label))
    }

    /// The chosen file was found: the other pictures of its folder follow in their order.
    fn take_place(&mut self) -> Result<bool, UiError> {
        let Some(search) = &mut self.tools.files.search else {
            return Ok(false);
        };
        let found: Option<PathBuf> = search.place().map(Into::into);
        if found.is_none() && search.busy() {
            return Ok(false);
        }
        self.tools.files.search = None;
        let found = found.and_then(|path| locate::place_in(&self.folder.areas, &path));
        let Some(place) = found else {
            return Ok(false);
        };
        self.settle(place);
        self.rebuild()?;
        Ok(true)
    }

    /// The picker handed over the new file: the picture as it is shown goes into it, coded on
    /// a thread of its own.
    pub fn picked_save(&mut self, kept: Kept, name: &str) {
        let Shown::Picture(picture) = &self.shown else {
            kept.discard_apart();
            return;
        };
        let (picture, turn, name) = (picture.clone(), self.view.turn, name.to_owned());
        self.tools.files.writing = Some((Instant::now(), name.clone()));
        let (tell, coded) = channel();
        let work = move || {
            let picture = match turn % 4 {
                0 => picture,
                turn => Arc::new(change::turned(&picture, turn)),
            };
            let bytes = save::encode(&picture, &name);
            let _ = tell.send((kept, name, bytes));
        };
        self.tools.files.coding = Some((self.tools.changes.now, coded));
        if self.inline_work {
            work();
        } else {
            std::thread::spawn(work);
        }
    }

    fn take_coded(&mut self) -> Result<bool, UiError> {
        let Some((number, coded)) = self.tools.files.coding.take() else {
            return Ok(false);
        };
        let (kept, name, bytes) = match coded.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                self.tools.files.coding = Some((number, coded));
                return Ok(false);
            }
            Err(TryRecvError::Disconnected) => return self.not_saved().map(|()| true),
        };
        let Some(bytes) = bytes else {
            kept.discard_apart();
            return self.not_saved().map(|()| true);
        };
        let then = std::mem::take(&mut self.tools.files.then);
        let to = Next { kept, name, then };
        self.tools.files.saves.start(to, bytes, number, true);
        self.take_saved()
    }

    fn not_saved(&mut self) -> Result<(), UiError> {
        self.tools.files.then = Then::Stay;
        self.tools.files.writing = None;
        self.toast(Tone::Danger, Label::key("images.save.failed"))
    }

    /// Takes the end of the saving, if it has ended.
    fn take_saved(&mut self) -> Result<bool, UiError> {
        let Some(ended) = self.tools.files.saves.ended() else {
            return Ok(false);
        };
        let kept = match ended.kept {
            Some(kept) if ended.result.is_ok() => kept,
            // the new file stays empty: the launcher removes it again
            lost => {
                if let Some(empty) = lost {
                    empty.discard_apart();
                }
                self.not_saved()?;
                return Ok(true);
            }
        };
        self.tools.files.writing = None;
        self.tools.changes.saved = ended.revision;
        let label = Label::key_seen("images.save.done", &[("name", &ended.name)]);
        self.toast(Tone::Success, label)?;
        if ended.then == Then::Stay && ended.revision == self.tools.changes.now {
            // the picture shown is that file now
            let search = Search::start(kept.file(), &ended.name, &self.folder.areas);
            self.tools.files.search = Some(search);
        }
        self.go(ended.then)?;
        Ok(true)
    }

    /// A save is under way: the window waits for it before it closes.
    pub fn saving(&self) -> bool {
        self.tools.files.coding.is_some() || self.tools.files.saves.running()
    }

    /// The picture as it is now is being saved: `then` follows it.
    pub(crate) fn follows_save(&mut self, then: Then) -> bool {
        let files = &mut self.tools.files;
        if files.coding.is_some() {
            files.then = then;
            return true;
        }
        files.saves.covers(self.tools.changes.now, then)
    }
}
