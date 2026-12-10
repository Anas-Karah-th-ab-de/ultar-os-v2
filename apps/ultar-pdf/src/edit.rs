//! Changing the document (DESKTOP-SPEC §9, OFFEN-PLAN 11.3): highlight the selected text,
//! leave a note, sign by hand (ink drawn with the pointer or a finger), fill in form fields.
//!
//! Every change is one incremental update appended to the document's bytes
//! (`ultar_office::pdfedit`), made on a thread of its own; the window shows the document
//! again from the new bytes and keeps its view. Taking a change back cuts the bytes at their
//! length before it. "Save" writes the bytes whole: into the file the document came from (a
//! copy beside it, moved onto it once complete; a copy of its own when another program
//! changed the file meanwhile), or – for a file the system picker handed over for reading
//! only – into a new file the person chooses ("save as").

use crate::app::{App, Out};
use crate::doc::DocState;
use crate::worker::{self, Source};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use ultar_office::pdfedit::{self, Change, EditError, FieldKind, Mark};
use ultar_office::stamp::{self, Stamp};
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

/// What a change thread hands back: the new bytes (or why not), the page whose picture
/// changed, and the length of the bytes it started from.
struct Job {
    result: Result<Vec<u8>, EditError>,
    page: Option<usize>,
    base: usize,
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
    /// The bytes' length before each change (taken back from the end).
    pub undo: Vec<usize>,
    /// The length that is saved (the file's).
    pub saved: usize,
    /// Where the document came from (where "save" writes) and how its file looked then.
    pub origin: Option<(Source, Option<Stamp>)>,
    job: Option<Receiver<Job>>,
    pub ask: Option<EditAsk>,
    /// A message for the edit bar (a key).
    pub status: Option<&'static str>,
    /// Night mode.
    pub night: bool,
    engine: Option<TextEngine>,
    pub close_after_save: bool,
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
        self.bytes.as_ref().is_some_and(|b| b.len() != self.saved)
    }

    /// A change is being written.
    pub fn busy(&self) -> bool {
        self.job.is_some()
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

fn now() -> String {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    pdf_date(unix)
}

/// The message key of a failed change.
fn error_key(e: EditError) -> &'static str {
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
        if !self.can_edit() || changes.is_empty() {
            return;
        }
        let have = self.edit.bytes.clone();
        if have.is_none() && self.edit.origin.is_none() {
            let Some(source) = self.doc.source().cloned() else {
                return;
            };
            let known = match &source {
                Source::Path(p) => Stamp::of_path(p),
                Source::File(f) => Stamp::of_file(f),
                Source::Bytes(_) => None,
            };
            self.edit.origin = Some((source, known));
        }
        let origin = self.edit.origin.as_ref().map(|o| o.0.clone());
        let (tx, rx) = channel();
        let stamp = now();
        let work = move || {
            let bytes = match (have, origin) {
                (Some(b), _) => Ok(b),
                (None, Some(source)) => worker::load(source)
                    .map(Arc::new)
                    .map_err(|_| EditError::Unreadable),
                (None, None) => Err(EditError::Unreadable),
            };
            let job = match bytes {
                Ok(b) => Job {
                    base: b.len(),
                    result: pdfedit::update(&b, &changes, &stamp),
                    page,
                },
                Err(e) => Job {
                    base: 0,
                    result: Err(e),
                    page,
                },
            };
            let _ = tx.send(job);
        };
        if std::thread::Builder::new()
            .name("pdf-edit".into())
            .spawn(work)
            .is_ok()
        {
            self.edit.job = Some(rx);
            self.edit.status = Some("pdf.edit.working");
        }
    }

    /// Takes a finished change: the document is shown again from the new bytes.
    pub(crate) fn edit_poll(&mut self) -> Result<(), UiError> {
        let Some(job) = self.edit.job.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return Ok(());
        };
        self.edit.job = None;
        match job.result {
            Ok(new) => {
                if self.edit.bytes.is_none() {
                    self.edit.saved = job.base;
                }
                self.edit.undo.push(job.base);
                self.show_bytes(Arc::new(new), job.page);
                self.edit.status = Some("pdf.edit.unsaved");
            }
            Err(e) => self.edit.status = Some(error_key(e)),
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
        let (Some(len), Some(bytes)) = (self.edit.undo.pop(), self.edit.bytes.clone()) else {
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

    /// Highlights the selected text.
    pub(crate) fn highlight(&mut self) -> Result<(), UiError> {
        let Some(sel) = self.pick.selection else {
            return Ok(());
        };
        let Some(text) = self.doc.text(sel.page) else {
            return Ok(());
        };
        let boxes = text.line_boxes(sel.first, sel.last);
        self.pick.selection = None;
        let mark = Mark::Highlight(boxes);
        self.commit(
            vec![Change::Mark {
                page: sel.page,
                mark,
            }],
            Some(sel.page),
        );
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

    /// A click on a field: a check box changes at once, a text field asks for its text.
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
            FieldKind::Text => {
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
        if value != f.value {
            if self.edit.engine.is_none() {
                self.edit.engine = TextEngine::new().ok();
            }
            let look = match self.edit.engine.as_mut() {
                Some(engine) => crate::look::look(engine, &value, f.size, f.multiline),
                None => Vec::new(),
            };
            let change = Change::Text {
                field: f.id,
                value,
                look,
            };
            self.commit(vec![change], Some(f.page));
        }
        self.rebuild()
    }

    /// Saves the changes (Ctrl+S).
    pub(crate) fn save(&mut self) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone().filter(|_| self.edit.dirty()) else {
            return Ok(());
        };
        match self.edit.origin.clone() {
            Some((Source::Path(path), known)) => {
                match save_path(&path, &bytes, known) {
                    Ok((target, copy)) => {
                        self.edit.status = Some(if copy {
                            "pdf.edit.saved_copy"
                        } else {
                            "pdf.edit.saved"
                        });
                        self.edit.saved = bytes.len();
                        let now = Stamp::of_path(&target);
                        self.edit.origin = Some((Source::Path(target), now));
                        if self.edit.close_after_save {
                            self.out.push(Out::Close);
                        }
                    }
                    Err(_) => self.edit.status = Some("pdf.edit.error.save"),
                }
                self.rebuild()
            }
            _ if self.picker => {
                let name = self.title_name().unwrap_or_else(|| "Dokument.pdf".into());
                self.out.push(Out::PickSave(name));
                self.edit.status = Some("pdf.edit.save_as");
                self.rebuild()
            }
            _ => {
                self.edit.status = Some("pdf.edit.error.save");
                self.rebuild()
            }
        }
    }

    /// The picker handed over the new file the person chose for "save as".
    pub fn picked_save(&mut self, mut kept: ultar_pick::Kept, name: &str) -> Result<(), UiError> {
        let Some(bytes) = self.edit.bytes.clone() else {
            kept.discard();
            return Ok(());
        };
        if kept.save(&bytes).is_ok() {
            self.edit.saved = bytes.len();
            self.edit.status = Some("pdf.edit.saved");
            self.doc.label = Some(name.to_owned());
            if self.edit.close_after_save {
                self.out.push(Out::Close);
            }
        } else {
            self.edit.status = Some("pdf.edit.error.save");
        }
        let title = self.title();
        self.out.push(Out::Title(title));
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

/// Writes `bytes` onto `path` whole: into a new file beside it, synced, then moved onto it.
/// When another program changed the file since it was opened (`known`), it stays and the
/// bytes go into a copy beside it (`true`). Returns where they went.
fn save_path(path: &Path, bytes: &[u8], known: Option<Stamp>) -> std::io::Result<(PathBuf, bool)> {
    use std::io::Write as _;
    let changed = known.is_some() && stamp::changed(known, Stamp::of_path(path));
    let target: PathBuf = if changed {
        stamp::copy_path(path).ok_or(std::io::ErrorKind::AlreadyExists)?
    } else {
        path.to_path_buf()
    };
    let dir = target.parent().ok_or(std::io::ErrorKind::NotFound)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{name}.ultar-pdf"));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
    if let Err(e) = written.and_then(|()| std::fs::rename(&temp, &target)) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok((target, changed))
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

    #[test]
    fn saving_replaces_the_file_whole_or_writes_a_copy_when_it_changed() {
        let dir = std::env::temp_dir().join(format!("ultar-pdf-save-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("a.pdf");
        let _ = std::fs::write(&path, b"old");
        let known = Stamp::of_path(&path);
        assert!(matches!(
            save_path(&path, b"new bytes", known),
            Ok((_, false))
        ));
        assert_eq!(
            std::fs::read(&path).unwrap_or_default(),
            b"new bytes".to_vec()
        );
        // another program wrote the file in between: a copy, the file stays
        let _ = std::fs::write(&path, b"theirs, longer");
        assert!(matches!(save_path(&path, b"mine", known), Ok((_, true))));
        assert_eq!(
            std::fs::read(&path).unwrap_or_default(),
            b"theirs, longer".to_vec()
        );
        let names: Vec<String> = std::fs::read_dir(&dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(
            names.iter().all(|n| !n.starts_with('.')),
            "no temporary file left: {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
