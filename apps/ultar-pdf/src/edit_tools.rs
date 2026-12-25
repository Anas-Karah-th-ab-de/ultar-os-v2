//! The tools of the edit bar that put something onto a page: highlight the selected text (or
//! take the highlight away again), leave a note, sign by hand with the pointer or a finger.

use crate::app::App;
use crate::edit::{
    error_key, now, ChangeWork, Changed, Drawn, EditAsk, Strokes, Tool, MAX_NOTE, MIN_STEP, PEN,
};
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::{self, Change, EditError, FieldId, Mark, NoteMark};
use ultar_ui::ui::UiError;

impl App {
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
            let new = pdfedit::update(&b, &[change], &stamp);
            new.map(Changed::from).map_err(error_key)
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
        self.edit.drawn.ink.clear();
        self.pick.selection = None;
        self.rebuild()
    }

    /// The signature is done: its strokes become ink on their pages.
    pub(crate) fn sign_done(&mut self) -> Result<(), UiError> {
        let mut by_page: Vec<(usize, Strokes)> = Vec::new();
        for (page, stroke) in std::mem::take(&mut self.edit.drawn.ink) {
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
        self.edit.drawn = Drawn::default();
        self.rebuild()
    }

    /// A stroke starts at a page point.
    pub(crate) fn stroke_start(&mut self, page: usize, p: (f32, f32)) {
        if self.edit.drawn.ink.len() < pdfedit::MAX_STROKES {
            self.edit.drawn.ink.push((page, vec![p]));
            self.edit.drawn.busy = true;
        }
    }

    /// The stroke goes on to a page point (on the page it started on).
    pub(crate) fn stroke_to(&mut self, p: (f32, f32)) {
        if !self.edit.drawn.busy {
            return;
        }
        if let Some((_, pts)) = self.edit.drawn.ink.last_mut() {
            let far = pts
                .last()
                .is_none_or(|l| (l.0 - p.0).hypot(l.1 - p.1) >= MIN_STEP);
            if far && pts.len() < pdfedit::MAX_INK_POINTS {
                pts.push(p);
            }
        }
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
