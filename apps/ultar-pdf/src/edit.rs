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

use crate::app::App;
use crate::doc::DocState;
use crate::edit_save::Origin;
use crate::worker::{self, Source};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::{self, Change, EditError, FieldId, FieldKind, Mark, NoteMark};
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
}

/// A question of the editing.
#[derive(Debug, Clone, PartialEq)]
pub enum EditAsk {
    /// The text of a new note at this place.
    Note { page: usize, at: (f32, f32) },
    /// A text field's value (index into the document's fields).
    Field(usize),
    /// A note of the document, to read.
    ShowNote(usize),
    /// Leaving with changes that are not saved.
    Leave,
}

/// The strokes of ink on one page.
type Strokes = Vec<Vec<(f32, f32)>>;

/// Pen width of a signature in points.
pub const PEN: f32 = 1.6;
/// A point closer than this to the last one of its stroke is not kept (points).
const MIN_STEP: f32 = 0.6;
/// Longest note.
pub const MAX_NOTE: usize = 2000;
/// Longest text for a field without `/MaxLen`.
pub const MAX_FIELD: usize = 500;

/// What a change thread hands back: the new bytes (or the message key of why not), the page
/// whose picture changed, the length of the bytes it started from, and the message once
/// done.
struct Job {
    result: Result<Vec<u8>, &'static str>,
    page: Option<usize>,
    base: usize,
    done: &'static str,
}

/// A change made on a thread of its own: from the document's bytes to the new ones.
pub(crate) type ChangeWork = Box<dyn FnOnce(Arc<Vec<u8>>) -> Result<Vec<u8>, &'static str> + Send>;

/// The thread writing a change, the one saving (`edit_save.rs`), and the signing service
/// (`edit_sign.rs`).
#[derive(Default)]
pub(crate) struct Writing {
    job: Option<Receiver<Job>>,
    pub saves: ultar_pick::Saves<()>,
    pub signer: Option<Arc<dyn crate::edit_sign::SignPort>>,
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
    /// The bytes' length and the state before each change (taken back from the end).
    before: Vec<(usize, u64)>,
    /// The state the window shows, the newest number given out, and the saved state.
    pub now: u64,
    last: u64,
    pub saved: u64,
}

impl Steps {
    /// A change was made to `base` bytes.
    fn made(&mut self, base: usize) {
        self.before.push((base, self.now));
        self.last += 1;
        self.now = self.last;
    }

    /// Takes the last change back: the length of the bytes before it.
    fn back(&mut self) -> Option<usize> {
        let (len, state) = self.before.pop()?;
        self.now = state;
        Some(len)
    }

    /// Whether there is nothing to take back.
    pub fn is_empty(&self) -> bool {
        self.before.is_empty()
    }
}

/// The editing state of the window.
#[derive(Default)]
pub(crate) struct Edit {
    /// The edit bar is shown.
    pub bar: bool,
    pub tool: Tool,
    /// The strokes drawn in sign mode, each on its page (reader coordinates).
    pub ink: Vec<(usize, Vec<(f32, f32)>)>,
    pub drawing: bool,
    /// The document's bytes with the changes so far (`None`: nothing changed yet).
    pub bytes: Option<Arc<Vec<u8>>>,
    pub steps: Steps,
    /// Where the document came from (where "save" writes) and how its file looked then.
    pub origin: Option<Origin>,
    pub writing: Writing,
    pub ask: Option<EditAsk>,
    /// A message for the edit bar (a key).
    pub status: Option<&'static str>,
    /// Night mode.
    pub night: bool,
    engine: Option<TextEngine>,
    /// Where the person wants to go from here, while a question, a change being written or a
    /// save stands before it.
    pub leave: Leaving,
    /// A finger that is down and has not moved yet (a tap on a field or a note).
    pub tap: Option<(u64, (f32, f32))>,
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

/// The message key of a failed change.
pub(crate) fn error_key(e: EditError) -> &'static str {
    match e {
        EditError::Encrypted => "pdf.edit.error.encrypted",
        EditError::Unreadable | EditError::Missing => "pdf.edit.error.unreadable",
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
        let work: ChangeWork =
            Box::new(move |b| pdfedit::update(&b, &changes, &stamp).map_err(error_key));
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
                (None, Some(source)) => worker::load(source).map(Arc::new).map_err(|_| unreadable),
                (None, None) => Err(unreadable),
            };
            let base = bytes.as_ref().map_or(0, |b| b.len());
            let result = bytes.and_then(work);
            let _ = tx.send(Job {
                result,
                page,
                base,
                done,
            });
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
        match job.result {
            Ok(new) => {
                self.edit.steps.made(job.base);
                self.show_bytes(Arc::new(new), job.page);
                self.edit.status = Some(job.done);
            }
            Err(key) => self.edit.status = Some(key),
        }
        if self.edit.leave != Leaving::Stay && self.edit.ask.is_none() {
            // asked to leave while the change was being written: it is not lost silently
            let to = std::mem::take(&mut self.edit.leave);
            return self.leave_doc(to);
        }
        self.rebuild()
    }

    fn show_bytes(&mut self, bytes: Arc<Vec<u8>>, page: Option<usize>) {
        self.edit.bytes = Some(Arc::clone(&bytes));
        self.doc = self.doc.reopened(bytes, page);
        self.update_wants();
    }

    /// Takes the last change back (Ctrl+Z).
    pub(crate) fn undo_change(&mut self) -> Result<(), UiError> {
        if self.edit.busy() {
            return Ok(());
        }
        let Some(bytes) = self.edit.bytes.clone() else {
            return Ok(());
        };
        let Some(len) = self.edit.steps.back() else {
            return Ok(());
        };
        let cut = Arc::new(bytes.get(..len).unwrap_or(&bytes).to_vec());
        self.show_bytes(cut, None);
        self.edit.status = Some(if self.edit.dirty() {
            "pdf.edit.unsaved"
        } else {
            "pdf.edit.undone"
        });
        self.rebuild()
    }

    /// Highlights the selected text; text that lies in a highlight already loses it.
    pub(crate) fn highlight(&mut self) -> Result<(), UiError> {
        let Some(sel) = self.pick.selection else {
            return Ok(());
        };
        let Some(text) = self.doc.text(sel.page) else {
            return Ok(());
        };
        let boxes = text.line_boxes(sel.first, sel.last);
        self.pick.selection = None;
        let page = sel.page;
        let stamp = now();
        // decided on the bytes that are changed: what the window knows of the document's
        // marks may still be from before the last change
        let work: ChangeWork = Box::new(move |b| {
            let doc = PdfDoc::open(b.to_vec()).map_err(|_| error_key(EditError::Unreadable))?;
            let change = match highlight_over(&doc.marks().highlights, page, &boxes) {
                Some(id) => Change::Remove { page, id },
                None => Change::Mark {
                    page,
                    mark: Mark::Highlight(boxes),
                },
            };
            pdfedit::update(&b, &[change], &stamp).map_err(error_key)
        });
        let say = ("pdf.edit.working", "pdf.edit.unsaved");
        self.run_change(work, Some(page), say);
        self.rebuild()
    }

    /// Takes the note that is shown off its page.
    pub(crate) fn remove_note(&mut self) -> Result<(), UiError> {
        if let Some(EditAsk::ShowNote(i)) = self.edit.ask.take() {
            let note = self.doc.marks.notes.get(i);
            if let Some((page, id)) = note.and_then(|n| Some((n.page, n.id?))) {
                self.commit(vec![Change::Remove { page, id }], Some(page));
            }
        }
        self.rebuild()
    }

    /// "Note": at the start of the selected text, or – without one – where the person taps.
    pub(crate) fn note_tool(&mut self) -> Result<(), UiError> {
        let at = self.pick.selection.and_then(|sel| {
            let text = self.doc.text(sel.page)?;
            let w = text.words.get(sel.first.min(sel.last))?;
            Some((sel.page, (w.x0, w.y1)))
        });
        match at {
            Some((page, at)) => self.edit.ask = Some(EditAsk::Note { page, at }),
            None => self.edit.tool = Tool::Note,
        }
        self.rebuild()
    }

    /// The note's text was given.
    pub(crate) fn add_note(&mut self, text: &str) -> Result<(), UiError> {
        let Some(EditAsk::Note { page, at }) = self.edit.ask.take() else {
            return self.rebuild();
        };
        let text: String = text.trim().chars().take(MAX_NOTE).collect();
        if !text.is_empty() {
            let mark = Mark::Note { at, text };
            self.commit(vec![Change::Mark { page, mark }], Some(page));
        }
        self.edit.tool = Tool::Select;
        self.rebuild()
    }

    /// Sign mode: the pointer or a finger draws on the page.
    pub(crate) fn sign_tool(&mut self) -> Result<(), UiError> {
        self.edit.tool = Tool::Sign;
        self.edit.ink.clear();
        self.pick.selection = None;
        self.rebuild()
    }

    /// The signature is done: its strokes become ink on their pages.
    pub(crate) fn sign_done(&mut self) -> Result<(), UiError> {
        let mut by_page: Vec<(usize, Strokes)> = Vec::new();
        for (page, stroke) in std::mem::take(&mut self.edit.ink) {
            match by_page.iter_mut().find(|(p, _)| *p == page) {
                Some((_, list)) => list.push(stroke),
                None => by_page.push((page, vec![stroke])),
            }
        }
        let one = (by_page.len() == 1).then(|| by_page[0].0);
        let changes = by_page
            .into_iter()
            .map(|(page, strokes)| Change::Mark {
                page,
                mark: Mark::Ink {
                    strokes,
                    width: PEN,
                },
            })
            .collect();
        self.commit(changes, one);
        self.edit.tool = Tool::Select;
        self.rebuild()
    }

    /// Leaves the note or sign mode without a change.
    pub(crate) fn cancel_tool(&mut self) -> Result<(), UiError> {
        self.edit.tool = Tool::Select;
        self.edit.ink.clear();
        self.edit.drawing = false;
        self.rebuild()
    }

    /// A stroke starts at a page point.
    pub(crate) fn stroke_start(&mut self, page: usize, p: (f32, f32)) {
        if self.edit.ink.len() < pdfedit::MAX_STROKES {
            self.edit.ink.push((page, vec![p]));
            self.edit.drawing = true;
        }
    }

    /// The stroke goes on to a page point (on the page it started on).
    pub(crate) fn stroke_to(&mut self, p: (f32, f32)) {
        if !self.edit.drawing {
            return;
        }
        if let Some((_, pts)) = self.edit.ink.last_mut() {
            let far = pts
                .last()
                .is_none_or(|l| (l.0 - p.0).hypot(l.1 - p.1) >= MIN_STEP);
            if far && pts.len() < pdfedit::MAX_INK_POINTS {
                pts.push(p);
            }
        }
    }

    /// A click on a field: a check box or radio button changes at once, a text field asks for
    /// its text, a list for its choice.
    pub(crate) fn field_click(&mut self, i: usize) -> Result<(), UiError> {
        let Some(f) = self.doc.marks.fields.get(i) else {
            return Ok(());
        };
        if f.read_only {
            self.edit.status = Some("pdf.edit.read_only");
            return self.rebuild();
        }
        match f.kind {
            FieldKind::Check => {
                let change = Change::Check {
                    field: f.id,
                    on: !f.on,
                };
                let page = f.page;
                self.commit(vec![change], Some(page));
                self.rebuild()
            }
            FieldKind::Radio => {
                if !f.on {
                    let (change, page) = (Change::Radio { field: f.id }, f.page);
                    self.commit(vec![change], Some(page));
                }
                self.rebuild()
            }
            FieldKind::Choice if f.options.is_empty() => Ok(()),
            FieldKind::Text | FieldKind::Choice => {
                self.edit.ask = Some(EditAsk::Field(i));
                self.rebuild()
            }
        }
    }

    /// The text field's new value.
    pub(crate) fn set_field(&mut self, text: &str) -> Result<(), UiError> {
        let Some(EditAsk::Field(i)) = self.edit.ask.take() else {
            return self.rebuild();
        };
        let Some(f) = self.doc.marks.fields.get(i).cloned() else {
            return self.rebuild();
        };
        let most = f.max_len.unwrap_or(MAX_FIELD).min(MAX_FIELD);
        let mut value: String = text.chars().take(most).collect();
        if !f.multiline {
            value = value.replace(['\n', '\r'], " ");
        }
        self.write_field(&f, value.clone(), &value);
        self.rebuild()
    }

    /// The option chosen in a list.
    pub(crate) fn choose_option(&mut self, option: usize) -> Result<(), UiError> {
        if let Some(EditAsk::Field(i)) = self.edit.ask.take() {
            if let Some(f) = self.doc.marks.fields.get(i).cloned() {
                if let Some(o) = f.options.get(option) {
                    self.write_field(&f, o.value.clone(), &o.shown);
                }
            }
        }
        self.rebuild()
    }

    /// Writes `value` into field `f`, drawn as `shown` (nothing when it is the same).
    fn write_field(&mut self, f: &pdfedit::FormField, value: String, shown: &str) {
        if value != f.value {
            if self.edit.engine.is_none() {
                self.edit.engine = TextEngine::new().ok();
            }
            let look = match self.edit.engine.as_mut() {
                Some(engine) => crate::look::look(engine, shown, f.size, f.multiline),
                None => Vec::new(),
            };
            let change = Change::Text {
                field: f.id,
                value,
                look,
            };
            self.commit(vec![change], Some(f.page));
        }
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

/// The highlight on `page` that holds the middle of every one of `boxes`.
fn highlight_over(marks: &[NoteMark], page: usize, boxes: &[[f32; 4]]) -> Option<FieldId> {
    let mid = |b: &[f32; 4]| ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let holds = |r: &[f32; 4]| {
        boxes
            .iter()
            .map(mid)
            .all(|(x, y)| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3])
    };
    let mut over = marks.iter().rev().filter(|h| h.page == page);
    over.find(|h| h.id.is_some() && !boxes.is_empty() && holds(&h.rect))
        .and_then(|h| h.id)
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
