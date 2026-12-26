//! Blacking out parts of the pages for good (OFFEN-PLAN 5.7): boxes are drawn over them, or words
//! are tapped, and after a question what lies under the boxes leaves the document
//! (`ultar_office::pdfedit::redact`: the page becomes a picture with black boxes, the words
//! beside them can still be searched, and the file is written anew without its earlier
//! revisions). Until the document is saved it can be taken back.

use crate::apart;
use crate::app::App;
use crate::edit::{error_key, ChangeWork, Changed, Drawn, EditAsk, Tool};
use crate::edit_build::{plain, wrapped};
use crate::raster::{Buf, Rgba};
use crate::state::rect_to_px;
use crate::wire::Work;
use ultar_office::pdfedit::{redact, Blackout, EditError};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, Label};

/// A box smaller than this (points, either way) is a tap.
const TAP: f32 = 4.0;
/// A tap this close to a word (points) means it.
const NEAR: f32 = 3.0;
/// Words of a line closer than this (parts of their height) are blacked out with the gap between.
const JOIN: f32 = 0.6;
/// Most boxes at a time.
const MOST: usize = 500;

/// Whether the box `r` (x0, y0, x1, y1) holds the point, or nearly.
fn holds(r: &[f32; 4], p: (f32, f32), near: f32) -> bool {
    let along = p.0 >= r[0] - near && p.0 <= r[2] + near;
    along && p.1 >= r[1] - near && p.1 <= r[3] + near
}

/// The box around two.
fn both(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether two boxes are neighbours on one line.
fn neighbours(a: &[f32; 4], b: &[f32; 4]) -> bool {
    let high = (a[3] - a[1]).min(b[3] - b[1]);
    let level = (a[1] - b[1]).abs() < high * 0.3 && (a[3] - b[3]).abs() < high * 0.3;
    level && a[0] - b[2] < high * JOIN && b[0] - a[2] < high * JOIN
}

impl EditAsk {
    /// How the button that answers the question looks: red where something is gone for good
    /// (board PdfBlackAsk), else as the main action (board PdfSignField); a note is only read.
    pub(crate) fn look(&self) -> ButtonVariant {
        match self {
            EditAsk::Black => ButtonVariant::Danger,
            EditAsk::ShowNote(_) => ButtonVariant::Plain,
            _ => ButtonVariant::Primary,
        }
    }
}

impl App {
    /// "Black out": what is selected is marked at once.
    pub(crate) fn black_tool(&mut self) -> Result<(), UiError> {
        self.edit.tool = Tool::Black;
        self.edit.drawn = Drawn::default();
        self.edit.status = None;
        if let Some(sel) = self.pick.selection.take() {
            let text = self.doc.text(sel.page);
            let words = text.as_ref().and_then(|t| {
                let last = sel.last.min(t.words.len().saturating_sub(1));
                t.words.get(sel.first..=last)
            });
            for word in words.unwrap_or_default() {
                self.black_box(sel.page, redact::ink(word));
            }
        }
        self.rebuild()
    }

    /// Marks a box; it grows together with a neighbour on its line.
    fn black_box(&mut self, page: usize, r: [f32; 4]) {
        let mut r = r;
        let black = &mut self.edit.drawn.black;
        black.retain(|(p, other)| {
            let joins = *p == page && neighbours(other, &r);
            if joins {
                r = both(*other, r);
            }
            !joins
        });
        if black.len() < MOST {
            black.push((page, r));
        }
    }

    /// The bar of the mode: what to do, "Black out", "Discard".
    pub(crate) fn black_buttons(&mut self, bar: NodeId) -> Result<(), UiError> {
        self.hint(bar, "pdf.black.hint")?;
        let done = Button::new(Label::key("pdf.black")).variant(ButtonVariant::Primary);
        let done = self.ui.add(bar, done)?;
        let none = self.edit.drawn.black.is_empty() || self.edit.busy();
        self.ui.set_disabled(done, none)?;
        self.nodes.edit.done = Some(done);
        self.nodes.edit.discard = Some(self.ui.add(bar, plain("pdf.edit.discard"))?);
        Ok(())
    }

    /// A press on a page: a box begins there.
    pub(crate) fn black_press(&mut self, page: usize, p: (f32, f32)) -> Result<bool, UiError> {
        let drawn = &mut self.edit.drawn;
        if drawn.black.len() < MOST {
            drawn.black.push((page, [p.0, p.1, p.0, p.1]));
            (drawn.corner, drawn.busy) = (Some(p), true);
        }
        Ok(true)
    }

    /// The pointer or finger goes on: the box reaches from where it began to here.
    pub(crate) fn black_drag(&mut self, pos: Point) -> Result<bool, UiError> {
        let last = self.edit.drawn.black.last().map(|(page, _)| *page);
        let (Some(page), Some(from)) = (last, self.edit.drawn.corner) else {
            return Ok(true);
        };
        if let Some(p) = self.point_on(page, pos) {
            if let Some((_, r)) = self.edit.drawn.black.last_mut() {
                *r = both([from.0, from.1, from.0, from.1], [p.0, p.1, p.0, p.1]);
            }
            self.draw()?;
        }
        Ok(true)
    }

    /// The press ended. A box too small to be one was a tap: on a box it takes that away, on a
    /// word it marks the word.
    pub(crate) fn black_release(&mut self) -> Result<bool, UiError> {
        let drawn = &mut self.edit.drawn;
        let (from, page) = (drawn.corner.take(), drawn.black.last().map(|(p, _)| *p));
        drawn.busy = false;
        let (Some(p), Some(page)) = (from, page) else {
            return Ok(true);
        };
        let tap = drawn.black.last();
        let tap = tap.is_some_and(|(_, r)| r[2] - r[0] < TAP && r[3] - r[1] < TAP);
        if tap {
            drawn.black.pop();
            let hit = drawn.black.iter();
            let hit = hit
                .clone()
                .position(|(q, r)| *q == page && holds(r, p, 0.0));
            if let Some(i) = hit {
                drawn.black.remove(i);
            } else if let Some(text) = self.doc.text(page) {
                let mut boxes = text.words.iter().map(redact::ink);
                if let Some(r) = boxes.find(|r| holds(r, p, NEAR)) {
                    self.black_box(page, r);
                }
            }
        }
        // (the buttons follow whether there is a box)
        self.rebuild()?;
        Ok(true)
    }

    /// A question with nothing to type: only what follows from a yes is said.
    pub(crate) fn only_asked(
        &mut self,
        dialog: NodeId,
        hint: &str,
    ) -> Result<Option<NodeId>, UiError> {
        self.ui.add(dialog, wrapped(Label::key(hint)))?;
        Ok(None)
    }

    /// The person said yes: what lies under the boxes leaves the document.
    pub(crate) fn black_out(&mut self) -> Result<(), UiError> {
        self.edit.ask = None;
        let mut pages: Vec<Blackout> = Vec::new();
        for (page, r) in std::mem::take(&mut self.edit.drawn).black {
            match pages.iter_mut().find(|b| b.page == page) {
                Some(b) => b.boxes.push(r),
                None => pages.push(Blackout {
                    page,
                    boxes: vec![r],
                }),
            }
        }
        self.edit.tool = Tool::Select;
        if pages.is_empty() {
            return self.rebuild();
        }
        // several pages: every one is shown anew
        let one = (pages.len() == 1).then(|| pages[0].page);
        let work: ChangeWork = Box::new(move |b| {
            let new = apart::change(&b, Work::Black(pages));
            new.map(|n| Changed::words(n.bytes)).map_err(|e| match e {
                EditError::Encrypted => error_key(e),
                _ => "pdf.black.error",
            })
        });
        self.run_change(work, one, ("pdf.black.working", "pdf.black.done"));
        self.rebuild()
    }

    /// The boxes over one page: dark, but what is under them can still be made out.
    pub(crate) fn paint_black(&self, buf: &mut Buf, page: usize, (ox, oy): (i32, i32)) {
        let Some(size) = self.doc.sizes.get(page).copied() else {
            return;
        };
        let accent = self.ui.env().palette().get(ColorRole::Accent);
        let edge = Rgba(accent.r, accent.g, accent.b, 255);
        let t = (self.ui.env().scale.round() as i32).max(1);
        for (_, r) in self.edit.drawn.black.iter().filter(|(p, _)| *p == page) {
            let r = (r[0], r[1], r[2], r[3]);
            let (l, top, rr, b) = rect_to_px(r, size, self.view.scale, self.view.rot);
            let (l, top) = (ox + l.floor() as i32, oy + top.floor() as i32);
            let (rr, b) = (ox + rr.ceil() as i32, oy + b.ceil() as i32);
            buf.blend(l, top, rr, b, Rgba(0, 0, 0, 170));
            buf.frame(l, top, rr, b, t, edge);
        }
    }
}
