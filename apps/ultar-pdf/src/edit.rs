//! Changing the document (DESKTOP-SPEC §9, OFFEN-PLAN 11.3): highlight the selected text,
//! leave a note, sign by hand (ink drawn with the pointer or a finger), fill in form fields,
//! take a note or a highlight away again.
//!
//! Every change is one incremental update appended to the document's bytes
//! (`ultar_office::pdfedit`), made on a thread of its own; the window shows the document
//! again from the new bytes and keeps its view. Taking a change back cuts the bytes at their
//! length before it. "Save" writes the bytes whole: into the file the document came from (a
//! copy beside it, moved onto it once complete; a copy of its own when another program
//! changed the file meanwhile), or – for a file the system picker handed over for reading
//! only – into a new file the person chooses ("save as").

use crate::apart;
use crate::app::App;
use crate::doc::DocState;
use crate::edit_save::Origin;
use crate::hold::{Held, Placing};
use crate::wire::Work;
use crate::worker::{self, Bytes, Source};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use ultar_office::pdfedit::{Change, EditError, FieldId};
use ultar_office::stamp::Stamp;
use ultar_ui::text::TextEngine;
use ultar_ui::ui::UiError;

/// What a press on the page does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Select text (and open fields and notes).
    #[default]
    Select,
    /// Place a note.
    Note,
    /// Sign: draw ink.
    Sign,
    /// Black out: draw boxes, tap words (`edit_black.rs`).
    Black,
}

/// A question of the editing.
#[derive(Debug, Clone, PartialEq)]
pub enum EditAsk {
    /// The text of a new note at this place.
    Note { page: usize, at: (f32, f32) },
    /// A text field's value (index into the document's fields).
    Field(usize),
    /// The name to be shown in a signature field that is signed digitally.
    Signature(FieldId),
    /// A note of the document, to read.
    ShowNote(usize),
    /// Leaving with changes that are not saved.
    Leave,
    /// Blacking out what lies under the boxes, for good.
    Black,
}

/// The strokes of ink on one page.
pub(crate) type Strokes = Vec<Vec<(f32, f32)>>;

/// Pen width of a signature in points.
pub const PEN: f32 = 1.6;
/// A point closer than this to the last one of its stroke is not kept (points).
pub(crate) const MIN_STEP: f32 = 0.6;
/// Longest note.
pub const MAX_NOTE: usize = 2000;
/// Longest text for a field without `/MaxLen`.
pub const MAX_FIELD: usize = 500;

/// How the document before a change comes back: cut off again (a change is appended to the
/// bytes), or – when the change wrote the file anew – the bytes as they were.
#[derive(Clone)]
enum Way {
    Cut(usize),
    Whole(Bytes),
}

/// The document before a change.
#[derive(Clone)]
pub(crate) struct Before {
    way: Way,
    /// The change was one of the words on the pages.
    words: bool,
}

impl Before {
    /// How `old` comes back from `new`.
    fn of(old: &Bytes, new: &Changed) -> Before {
        let way = match new.bytes.starts_with(old) {
            true => Way::Cut(old.len()),
            false => Way::Whole(Arc::clone(old)),
        };
        Before {
            way,
            words: new.words,
        }
    }
}

/// What a change thread hands back: the new bytes with the way back (or the message key of why
/// not), the page whose picture changed, and the message once done.
struct Job {
    result: Result<(Changed, Before), &'static str>,
    page: Option<usize>,
    done: &'static str,
}

/// The new bytes, and a message of their own when there is more to say than the usual one.
pub(crate) struct Changed {
    pub bytes: Bytes,
    pub say: Option<&'static str>,
    /// Who made the time stamp of the signature the message is about.
    pub stamped_by: String,
    /// The pages have other words than before (reading a scan, blacking out).
    pub words: bool,
}

impl From<Bytes> for Changed {
    fn from(bytes: Bytes) -> Changed {
        Changed {
            bytes,
            say: None,
            stamped_by: String::new(),
            words: false,
        }
    }
}

impl Changed {
    /// New bytes whose pages have other words.
    pub fn words(bytes: Bytes) -> Changed {
        Changed {
            words: true,
            ..Changed::from(bytes)
        }
    }
}

/// A change made on a thread of its own: from the document's bytes to the new ones.
pub(crate) type ChangeWork = Box<dyn FnOnce(Bytes) -> Result<Changed, &'static str> + Send>;

/// The thread writing a change and the one saving (`edit_save.rs`).
#[derive(Default)]
pub(crate) struct Writing {
    job: Option<Receiver<Job>>,
    /// The change is a move of the picked annotation (`hold.rs`).
    pub placing: Option<Placing>,
    pub saves: ultar_pick::Saves<()>,
}

/// Where the person goes from the document shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Leaving {
    /// Nowhere.
    #[default]
    Stay,
    /// The window closes.
    Close,
    /// Another document, which the person is asked for.
    Open,
    /// The document this entry names ([`App::open_entry`]).
    Entry(String),
}

/// The states the document went through. Each change makes a state with a number of its own:
/// the length of the bytes does not tell two of them apart (a note taken back after saving
/// and another one of the same length look the same).
#[derive(Default)]
pub(crate) struct Steps {
    /// The way back and the state before each change (taken back from the end).
    before: Vec<(Before, u64)>,
    /// The state the window shows, the newest number given out, and the saved state.
    pub now: u64,
    last: u64,
    pub saved: u64,
}

impl Steps {
    /// A change was made; `before`: the way back.
    fn made(&mut self, before: Before) {
        self.before.push((before, self.now));
        self.last += 1;
        self.now = self.last;
    }

    /// Takes the last change back: the way to the bytes before it.
    fn back(&mut self) -> Option<Before> {
        let (before, state) = self.before.pop()?;
        self.now = state;
        Some(before)
    }

    /// The length of the bytes before the last change, if it was appended to them.
    pub fn last_base(&self) -> Option<usize> {
        match self.before.last()?.0.way {
            Way::Cut(len) => Some(len),
            Way::Whole(_) => None,
        }
    }

    /// Whether there is nothing to take back.
    pub fn is_empty(&self) -> bool {
        self.before.is_empty()
    }
}

/// What is being drawn on the pages and is not in the document yet (reader coordinates).
#[derive(Default)]
pub(crate) struct Drawn {
    /// The strokes of the sign mode, each on its page.
    pub ink: Vec<(usize, Vec<(f32, f32)>)>,
    /// The boxes to be blacked out, each on its page.
    pub black: Vec<(usize, [f32; 4])>,
    /// Where the box being drawn was begun.
    pub corner: Option<(f32, f32)>,
    /// A stroke or a box is being drawn.
    pub busy: bool,
}

/// The editing state of the window.
#[derive(Default)]
pub(crate) struct Edit {
    /// The edit bar is shown.
    pub bar: bool,
    pub tool: Tool,
    pub drawn: Drawn,
    /// The document's bytes with the changes so far (`None`: nothing changed yet).
    pub bytes: Option<Bytes>,
    pub steps: Steps,
    /// Where the document came from (where "save" writes) and how its file looked then.
    pub origin: Option<Origin>,
    pub writing: Writing,
    pub ask: Option<EditAsk>,
    /// A message for the edit bar (a key).
    pub status: Option<&'static str>,
    /// The name in it: who made the time stamp.
    pub stamped_by: String,
    /// Night mode.
    pub night: bool,
    pub engine: Option<TextEngine>,
    /// Where the person wants to go from here, while a question, a change being written or a
    /// save stands before it.
    pub leave: Leaving,
    /// A finger that is down and has not moved yet (a tap on a field or a note).
    pub tap: Option<(u64, (f32, f32))>,
    /// What is picked on the page (`hold.rs`).
    pub held: Option<Held>,
}

impl Edit {
    /// Nothing changed yet, night mode as given.
    pub fn with_night(night: bool) -> Edit {
        Edit {
            night,
            ..Edit::default()
        }
    }

    /// There are changes that are not saved.
    pub fn dirty(&self) -> bool {
        self.steps.now != self.steps.saved
    }

    /// A change is being written.
    pub fn busy(&self) -> bool {
        self.writing.job.is_some()
    }
}

/// The modification date of new annotations (`D:YYYYMMDDHHmmSSZ`, UTC).
pub fn pdf_date(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // civil date from days since 1970-01-01 (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

pub(crate) fn now() -> String {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    pdf_date(unix)
}

/// A change that needs nothing but the document.
pub(crate) fn plain_change(work: Work) -> ChangeWork {
    Box::new(move |bytes| {
        let new = apart::change(&bytes, work).map_err(error_key)?;
        Ok(Changed::from(new.bytes))
    })
}

/// The message key of a failed change.
pub(crate) fn error_key(e: EditError) -> &'static str {
    match e {
        EditError::Encrypted => "pdf.edit.error.encrypted",
        EditError::Unreadable | EditError::Missing => "pdf.edit.error.unreadable",
        EditError::Unfit => "pdf.sign.field_wants",
    }
}

impl App {
    /// Whether the document can be changed now (open, nothing being written).
    pub(crate) fn can_edit(&self) -> bool {
        self.doc.state == DocState::Open && !self.edit.busy()
    }

    /// Writes `changes` on a thread of its own; `page` is the page whose picture changes
    /// (`None`: several).
    pub(crate) fn commit(&mut self, changes: Vec<Change>, page: Option<usize>) {
        if changes.is_empty() {
            return;
        }
        let stamp = now();
        let work = plain_change(Work::Update { changes, stamp });
        self.run_change(work, page, ("pdf.edit.working", "pdf.edit.unsaved"));
    }

    /// Runs `work` on a thread of its own over the document's bytes (read from where it came
    /// from before the first change); `say` is the message while it runs and once done.
    pub(crate) fn run_change(
        &mut self,
        work: ChangeWork,
        page: Option<usize>,
        say: (&'static str, &'static str),
    ) {
        if !self.can_edit() {
            return;
        }
        let have = self.edit.bytes.clone();
        if have.is_none() && self.edit.origin.is_none() {
            let Some(source) = self.doc.source().cloned() else {
                return;
            };
            self.edit.origin = Some(match source {
                Source::Path(p) => {
                    let known = Stamp::of_path(&p);
                    Origin::Path(p, known)
                }
                other => Origin::Ask(other),
            });
        }
        let origin = self.edit.origin.as_ref().and_then(Origin::source);
        let (tx, rx) = channel();
        let (working, done) = say;
        let thread = move || {
            let unreadable = error_key(EditError::Unreadable);
            let bytes = match (have, origin) {
                (Some(b), _) => Ok(b),
                (None, Some(source)) => worker::load(source).map_err(|_| unreadable),
                (None, None) => Err(unreadable),
            };
            let result = bytes.and_then(|old| {
                let new = work(Arc::clone(&old))?;
                let before = Before::of(&old, &new);
                Ok((new, before))
            });
            let _ = tx.send(Job { result, page, done });
        };
        if std::thread::Builder::new()
            .name("pdf-edit".into())
            .spawn(thread)
            .is_ok()
        {
            self.edit.writing.job = Some(rx);
            self.edit.status = Some(working);
        }
    }

    /// Takes a finished change: the document is shown again from the new bytes.
    pub(crate) fn edit_poll(&mut self) -> Result<(), UiError> {
        let rx = self.edit.writing.job.as_ref();
        let Some(job) = rx.and_then(|rx| rx.try_recv().ok()) else {
            return Ok(());
        };
        self.edit.writing.job = None;
        self.text_read();
        let placed = self.edit.writing.placing.take();
        let done = job.result.is_ok();
        match job.result {
            Ok((new, before)) => {
                // a further move of the same annotation takes the place of the last one
                let again = placed.is_some_and(|p| p.again);
                let first = again.then(|| self.edit.steps.back()).flatten();
                self.edit.steps.made(first.unwrap_or(before));
                self.edit.status = Some(new.say.unwrap_or(job.done));
                self.edit.stamped_by = new.stamped_by;
                self.show_bytes(new.bytes, job.page, new.words)?;
            }
            Err(key) => self.edit.status = Some(key),
        }
        if placed.is_some_and(|p| self.hold_written(p, done)) {
            return Ok(());
        }
        if self.edit.leave != Leaving::Stay && self.edit.ask.is_none() {
            // asked to leave while the change was being written: it is not lost silently
            let to = std::mem::take(&mut self.edit.leave);
            return self.leave_doc(to);
        }
        self.rebuild()
    }

    /// Shows the document from `bytes`. `page`: the one that looks different (`None`: any may),
    /// `words`: the pages have other words too.
    fn show_bytes(
        &mut self,
        bytes: Bytes,
        page: Option<usize>,
        words: bool,
    ) -> Result<(), UiError> {
        self.edit.bytes = Some(Arc::clone(&bytes));
        self.doc = self.doc.reopened(bytes, page);
        if words {
            self.doc.forget_texts();
            self.pick.selection = None;
        }
        // hits of other words are none, and a search that was under way ended with the old document
        if self.find.hits.active() && (words || !self.find.hits.done()) {
            let query = self.find.hits.query.clone();
            self.start_search(&query)?;
        }
        self.update_wants();
        Ok(())
    }

    /// Takes the last change back (Ctrl+Z).
    pub(crate) fn undo_change(&mut self) -> Result<(), UiError> {
        if self.edit.busy() {
            return Ok(());
        }
        let Some(bytes) = self.edit.bytes.clone() else {
            return Ok(());
        };
        let Some(before) = self.edit.steps.back() else {
            return Ok(());
        };
        let old = match before.way {
            Way::Cut(len) => bytes.first(len).map_or(bytes, Arc::new),
            Way::Whole(old) => old,
        };
        self.edit.held = None;
        self.show_bytes(old, None, before.words)?;
        self.edit.status = Some(if self.edit.dirty() {
            "pdf.edit.unsaved"
        } else {
            "pdf.edit.undone"
        });
        self.rebuild()
    }

    /// Night mode on or off (kept for the next start).
    pub(crate) fn toggle_night(&mut self) -> Result<(), UiError> {
        self.edit.night = !self.edit.night;
        let _ = std::fs::write(
            self.data.join(NIGHT_FILE),
            if self.edit.night { "1" } else { "0" },
        );
        self.rebuild()
    }
}

/// File below `app:data` that keeps night mode.
pub const NIGHT_FILE: &str = "night";

/// Whether night mode was on last time.
pub fn night_kept(data: &Path) -> bool {
    std::fs::read(data.join(NIGHT_FILE)).is_ok_and(|b| b.starts_with(b"1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_is_written_as_pdf_wants() {
        assert_eq!(pdf_date(0), "D:19700101000000Z");
        // 2026-12-10 12:34:56 UTC
        assert_eq!(pdf_date(1_796_906_096), "D:20261210123456Z");
        // 2024-02-29 (a leap day)
        assert_eq!(pdf_date(1_709_164_800), "D:20240229000000Z");
    }
}
