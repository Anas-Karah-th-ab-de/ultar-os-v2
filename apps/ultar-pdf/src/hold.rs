//! What is picked on the page (OFFEN-PLAN 11.3): an annotation to be moved, made larger or
//! smaller or deleted, or a field to fill in. While the edit bar is shown, a press on an
//! annotation picks it; dragging moves it, its corners change its size. With the keyboard
//! "Next" goes from one to the next, the arrow keys move, + and − change the size, Delete
//! takes it away, Escape lets go.
//!
//! The picked thing follows the pointer at once ([`Held::rect`]) and is written when it is
//! let go. While a change is being written it may already move on: what was reached meanwhile
//! is written next ([`App::hold_written`]). Moves of the same thing one after the other are
//! one change: "Undo" brings it back to where it was picked up.

use crate::app::App;
use crate::edit::{error_key, now, ChangeWork, Changed, EditAsk, Tool};
use crate::state::Rot;
use std::sync::Arc;
use ultar_office::pdfedit::place::MIN_SIDE;
use ultar_office::pdfedit::{self, Change, FieldId, PieceKind};
use ultar_ui::event::{Key, Modifiers};
use ultar_ui::geom::Point;
use ultar_ui::ui::UiError;

/// How far a press moves before it drags (logical pixels).
const SLOP: f32 = 4.0;
/// How far an arrow key moves the picked thing, and with Shift (points).
const STEP: f32 = 8.0;
const FINE: f32 = 1.0;
/// One step of "larger" and "smaller".
const GROW: f32 = 1.1;
/// How far inside a corner its handle reaches, and how far outside for the pointer and for a
/// finger (logical pixels; a finger needs 44).
const INNER: f32 = 10.0;
const OUTER: f32 = 12.0;
const OUTER_FINGER: f32 = 34.0;

/// How near the edge of the page area a drag scrolls, and how far with each move (logical
/// pixels).
const EDGE: f32 = 16.0;
const SCROLL: f32 = 24.0;

type Box4 = [f32; 4];

/// What the picked thing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    Piece(PieceKind),
    Field,
    Signature,
}

/// Where the pointer took hold: the whole thing, or a corner (`true`: the one with the larger
/// x, the larger y of the page's coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Body,
    Corner(bool, bool),
}

/// The pointer or a finger holds the picked thing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grab {
    part: Part,
    /// Where it was pressed: in the window and on the page.
    at: (f32, f32),
    from: (f32, f32),
    /// The thing's box then.
    start: Box4,
    pub moved: bool,
    /// The finger, when it is one.
    pub finger: Option<u64>,
}

/// The change being written is a move of this annotation; `again`: it takes the place of the
/// one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placing {
    id: FieldId,
    pub again: bool,
}

/// The thing picked on the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Held {
    pub id: FieldId,
    pub what: What,
    pub page: usize,
    /// Its box as shown (the reader's page coordinates).
    pub rect: Box4,
    /// Its box in the file, or in the change being written.
    kept: Box4,
    /// Its box in the page's picture.
    pub drawn: Box4,
    pub grab: Option<Grab>,
    /// The state of the document its last move made: the next move takes its place.
    step: Option<u64>,
}

impl Held {
    fn new(id: FieldId, what: What, page: usize, rect: Box4) -> Held {
        Held {
            id,
            what,
            page,
            rect,
            kept: rect,
            drawn: rect,
            grab: None,
            step: None,
        }
    }

    pub fn movable(&self) -> bool {
        matches!(self.what, What::Piece(_))
    }

    pub fn resizable(&self) -> bool {
        matches!(self.what, What::Piece(k) if k != PieceKind::Note)
    }

    /// The sides keep their ratio: a signature is not squeezed.
    fn keeps_ratio(&self) -> bool {
        matches!(self.what, What::Piece(PieceKind::Ink | PieceKind::Stamp))
    }
}

/// `r` moved by `by` and kept on a page of `size` (what is larger than the page covers it).
fn moved(r: Box4, by: (f32, f32), size: (f32, f32)) -> Box4 {
    let along = |a: f32, b: f32, by: f32, room: f32| {
        let free = room - (b - a);
        (a + by).clamp(free.min(0.0), free.max(0.0))
    };
    let (x, y) = (
        along(r[0], r[2], by.0, size.0),
        along(r[1], r[3], by.1, size.1),
    );
    [x, y, x + r[2] - r[0], y + r[3] - r[1]]
}

/// `r` with its corner pulled to `p`; the opposite corner stays, the page is not left.
/// `ratio`: the sides keep theirs.
fn sized(r: Box4, corner: (bool, bool), p: (f32, f32), size: (f32, f32), ratio: bool) -> Box4 {
    let (w0, h0) = ((r[2] - r[0]).max(0.1), (r[3] - r[1]).max(0.1));
    // the length from the corner that stays, and the room on the page
    let side = |far: bool, a: f32, b: f32, p: f32, room: f32| {
        if far {
            (p - a, room - a)
        } else {
            (b - p, b)
        }
    };
    let (w, w_room) = side(corner.0, r[0], r[2], p.0, size.0);
    let (h, h_room) = side(corner.1, r[1], r[3], p.1, size.1);
    let (w, h) = if ratio {
        let most = (w_room / w0).min(h_room / h0);
        let least = (MIN_SIDE / w0.max(h0)).min(most);
        let k = (w / w0).max(h / h0).clamp(least, most);
        (w0 * k, h0 * k)
    } else {
        let fit = |v: f32, old: f32, room: f32| v.clamp(MIN_SIDE.min(old).min(room), room);
        (fit(w, w0, w_room), fit(h, h0, h_room))
    };
    let (x0, x1) = if corner.0 {
        (r[0], r[0] + w)
    } else {
        (r[2] - w, r[2])
    };
    let (y0, y1) = if corner.1 {
        (r[1], r[1] + h)
    } else {
        (r[3] - h, r[3])
    };
    [x0, y0, x1, y1]
}

/// `r` made `k` times as large around its middle, on a page of `size`.
fn grown(r: Box4, k: f32, size: (f32, f32)) -> Box4 {
    let (w0, h0) = ((r[2] - r[0]).max(0.1), (r[3] - r[1]).max(0.1));
    let most = (size.0 / w0).min(size.1 / h0);
    let k = k.clamp((MIN_SIDE / w0.max(h0)).min(1.0), most.max(0.01));
    let (w, h) = (w0 * k, h0 * k);
    let (x, y) = ((r[0] + r[2] - w) / 2.0, (r[1] + r[3] - h) / 2.0);
    moved([x, y, x + w, y + h], (0.0, 0.0), size)
}

/// A step on the screen (y down) as a step on a page turned by `rot` (y up).
fn on_page(step: (f32, f32), rot: Rot) -> (f32, f32) {
    let (x, y) = step;
    match rot {
        Rot::None => (x, -y),
        Rot::Cw => (y, x),
        Rot::Half => (-x, y),
        Rot::Ccw => (-y, -x),
    }
}

impl App {
    /// The size of the page the picked thing is on.
    fn held_page_size(&self) -> Option<(f32, f32)> {
        let page = self.edit.held.as_ref()?.page;
        self.doc.sizes.get(page).copied()
    }

    /// The part of the picked thing under a window point.
    pub(crate) fn part_at(&mut self, pos: Point, finger: bool) -> Option<Part> {
        let h = self
            .edit
            .held
            .clone()
            .filter(|h| self.edit.bar && h.movable())?;
        let body = self.rect_area(h.page, h.rect)?;
        if h.resizable() {
            let outer = if finger { OUTER_FINGER } else { OUTER };
            let inner = INNER.min(body.w.min(body.h) / 3.0);
            let (cx, cy) = (body.x + body.w / 2.0, body.y + body.h / 2.0);
            for (far_x, far_y) in [(false, false), (false, true), (true, false), (true, true)] {
                let x = h.rect[if far_x { 2 } else { 0 }];
                let y = h.rect[if far_y { 3 } else { 1 }];
                let c = self.rect_area(h.page, [x, y, x, y])?;
                let out = |d: f32, away: f32| if away < 0.0 { -d } else { d };
                let (dx, dy) = (out(pos.x - c.x, c.x - cx), out(pos.y - c.y, c.y - cy));
                if (-inner..=outer).contains(&dx) && (-inner..=outer).contains(&dy) {
                    return Some(Part::Corner(far_x, far_y));
                }
            }
        }
        body.contains(pos).then_some(Part::Body)
    }

    /// The pointer or a finger takes hold of the picked thing.
    pub(crate) fn hold_grab(&mut self, pos: Point, part: Part, finger: Option<u64>) {
        let Some((page, start)) = self.edit.held.as_ref().map(|h| (h.page, h.rect)) else {
            return;
        };
        let from = self.point_on(page, pos);
        if let (Some(h), Some(from)) = (self.edit.held.as_mut(), from) {
            h.grab = Some(Grab {
                part,
                at: (pos.x, pos.y),
                from,
                start,
                moved: false,
                finger,
            });
        }
    }

    /// The annotation on top at a point of `page`; a press on it picks it.
    pub(crate) fn hold_at(&mut self, page: usize, p: (f32, f32)) -> bool {
        let inside = |r: &Box4| p.0 >= r[0] && p.0 <= r[2] && p.1 >= r[1] && p.1 <= r[3];
        let pieces = self.doc.marks.pieces.iter().rev();
        let mut under = pieces.filter(|x| x.page == page && inside(&x.rect));
        let Some(piece) = under.next() else {
            return false;
        };
        let (id, what) = (piece.id, What::Piece(piece.kind));
        // the marks may still be from before the last move of the thing already picked
        if self.edit.held.as_ref().is_none_or(|h| h.id != id) {
            self.edit.held = Some(Held::new(id, what, page, piece.rect));
        }
        true
    }

    /// The pointer moved while it holds the picked thing.
    pub(crate) fn hold_drag(&mut self, pos: Point) -> Result<bool, UiError> {
        let Some((page, grab)) = self
            .edit
            .held
            .as_ref()
            .and_then(|h| Some((h.page, h.grab?)))
        else {
            return Ok(false);
        };
        let far = (pos.x - grab.at.0).hypot(pos.y - grab.at.1) > SLOP;
        if !grab.moved && !far {
            return Ok(true);
        }
        let pos = self.hold_edge(pos)?;
        let (Some(p), Some(size)) = (self.point_on(page, pos), self.held_page_size()) else {
            return Ok(true);
        };
        if let Some(h) = self.edit.held.as_mut() {
            let by = (p.0 - grab.from.0, p.1 - grab.from.1);
            let s = grab.start;
            h.rect = match grab.part {
                Part::Body => moved(s, by, size),
                Part::Corner(x, y) => {
                    let corner = (s[if x { 2 } else { 0 }], s[if y { 3 } else { 1 }]);
                    let to = (corner.0 + by.0, corner.1 + by.1);
                    sized(s, (x, y), to, size, h.keeps_ratio())
                }
            };
            h.grab = Some(Grab {
                moved: true,
                ..grab
            });
            self.draw()?;
        }
        Ok(true)
    }

    /// The pointer on its way with the picked thing, kept inside the page area; at its upper
    /// or lower edge the pages scroll on.
    fn hold_edge(&mut self, pos: Point) -> Result<Point, UiError> {
        let Some(area) = self.page_area() else {
            return Ok(pos);
        };
        let (top, bottom) = (area.y + EDGE, area.y + area.h - EDGE);
        let by = if pos.y > bottom {
            SCROLL
        } else if pos.y < top {
            -SCROLL
        } else {
            0.0
        };
        if by != 0.0 {
            self.scroll_by(0.0, by * self.ui.env().scale)?;
        }
        let within = |v: f32, from: f32, len: f32| v.clamp(from, (from + len - 1.0).max(from));
        Ok(Point::new(
            within(pos.x, area.x, area.w),
            within(pos.y, area.y, area.h),
        ))
    }

    /// The pointer lets go: a drag is written, a click on a note shows its text.
    pub(crate) fn hold_release(&mut self) -> Result<bool, UiError> {
        let Some(h) = self.edit.held.as_mut() else {
            return Ok(false);
        };
        let Some(grab) = h.grab.take() else {
            return Ok(false);
        };
        let id = h.id;
        if grab.moved {
            self.place_held();
        } else if let Some(i) = self.note_of(id) {
            self.edit.ask = Some(EditAsk::ShowNote(i));
        }
        self.rebuild()?;
        Ok(true)
    }

    /// The touch was taken away (the system needs it): the thing goes back.
    pub(crate) fn hold_cancel(&mut self) -> Result<(), UiError> {
        if let Some(h) = self.edit.held.as_mut() {
            if h.grab.take().is_some() {
                h.rect = h.kept;
                return self.draw();
            }
        }
        Ok(())
    }

    /// The note with the object `id` (index into the document's notes).
    fn note_of(&self, id: FieldId) -> Option<usize> {
        self.doc.marks.notes.iter().position(|n| n.id == Some(id))
    }

    /// Lets go of the picked thing; `true` when there was one.
    pub(crate) fn hold_none(&mut self) -> bool {
        self.edit.held.take().is_some()
    }

    /// Writes where the picked thing is now. While another change is being written nothing
    /// happens yet: [`App::hold_written`] comes back to it.
    fn place_held(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some(h) = self.edit.held.as_mut().filter(|h| h.rect != h.kept) else {
            return;
        };
        h.kept = h.rect;
        let (page, id, to) = (h.page, h.id, h.rect);
        let again = h.step == Some(self.edit.steps.now);
        let base = self.edit.steps.last_base().filter(|_| again);
        let stamp = now();
        let work: ChangeWork = Box::new(move |b| {
            // the last move of the same thing is replaced: from the bytes before it
            let b = match base.and_then(|len| b.get(..len)) {
                Some(before) => Arc::new(before.to_vec()),
                None => b,
            };
            let new = pdfedit::update(&b, &[Change::Place { page, id, to }], &stamp);
            new.map(Changed::from).map_err(error_key)
        });
        self.run_change(work, Some(page), ("pdf.edit.working", "pdf.edit.unsaved"));
        if self.edit.busy() {
            let again = base.is_some();
            self.edit.writing.placing = Some(Placing { id, again });
        }
    }

    /// The move `placed` is written (`done`) or failed: what the thing did since is written
    /// next. `true`: it is being written.
    pub(crate) fn hold_written(&mut self, placed: Placing, done: bool) -> bool {
        let state = self.edit.steps.now;
        let same = |h: &&mut Held| h.id == placed.id;
        let Some(h) = self.edit.held.as_mut().filter(same) else {
            return false;
        };
        if !done {
            self.edit.held = None;
            return false;
        }
        h.step = Some(state);
        self.place_held();
        self.edit.busy()
    }

    /// The pictures shown are the document's as it is now.
    pub(crate) fn hold_drawn(&mut self) {
        if !self.edit.busy() && !self.doc.pending() {
            if let Some(h) = self.edit.held.as_mut() {
                h.drawn = h.kept;
            }
        }
    }

    /// The picked thing made larger (`dir > 0`) or smaller by one step.
    pub(crate) fn hold_size(&mut self, dir: i8) -> Result<(), UiError> {
        let k = if dir > 0 { GROW } else { 1.0 / GROW };
        let size = self.held_page_size();
        if let (Some(h), Some(size)) = (self.edit.held.as_mut(), size) {
            if h.resizable() {
                h.rect = grown(h.rect, k, size);
                self.place_held();
            }
        }
        self.draw()
    }

    /// Takes the picked annotation off its page.
    pub(crate) fn hold_delete(&mut self) -> Result<(), UiError> {
        let gone = self.edit.held.as_ref().filter(|h| h.movable());
        let Some((page, id)) = gone.map(|h| (h.page, h.id)) else {
            return Ok(());
        };
        if self.can_edit() {
            self.edit.held = None;
            self.commit(vec![Change::Remove { page, id }], Some(page));
        }
        self.rebuild()
    }

    /// Everything on the pages that can be picked, in reading order.
    fn things(&self) -> Vec<Held> {
        let marks = &self.doc.marks;
        let pieces = marks.pieces.iter();
        let mut all: Vec<Held> = pieces
            .map(|x| Held::new(x.id, What::Piece(x.kind), x.page, x.rect))
            .collect();
        let fields = marks.fields.iter().filter(|f| !f.read_only);
        all.extend(fields.map(|f| Held::new(f.id, What::Field, f.page, f.rect)));
        let signatures = marks.signatures.iter().filter(|s| !s.signed);
        all.extend(signatures.map(|s| Held::new(s.id, What::Signature, s.page, s.rect)));
        all.sort_by(|a, b| {
            let (a, b) = (
                (a.page, -a.rect[3], a.rect[0]),
                (b.page, -b.rect[3], b.rect[0]),
            );
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.total_cmp(&b.2))
        });
        all
    }

    /// Whether the document has anything to pick.
    pub(crate) fn has_things(&self) -> bool {
        !self.things().is_empty()
    }

    /// "Next": the field or annotation after the picked one, else the first from the page
    /// shown on; it is scrolled into view.
    pub(crate) fn hold_next(&mut self) -> Result<(), UiError> {
        let all = self.things();
        let id = self.edit.held.as_ref().map(|h| h.id);
        let at = id.and_then(|id| all.iter().position(|h| h.id == id));
        let next = match at {
            Some(i) => (i + 1) % all.len(),
            None => {
                let shown = all.iter().position(|h| h.page >= self.view.page);
                shown.unwrap_or(0)
            }
        };
        let Some(h) = all.get(next).cloned() else {
            return Ok(());
        };
        let (page, rect) = (h.page, h.rect);
        self.edit.held = Some(h);
        self.edit.status = None;
        self.rebuild()?;
        self.reveal(page, (rect[0], rect[1], rect[2], rect[3]))?;
        match self.nodes.edit.next {
            Some(n) => self.ui.focus(n),
            None => Ok(()),
        }
    }

    /// "Read", "Fill in" or "Sign": what a click on the picked thing does.
    pub(crate) fn hold_use(&mut self) -> Result<(), UiError> {
        let Some((id, what)) = self.edit.held.as_ref().map(|h| (h.id, h.what)) else {
            return Ok(());
        };
        match what {
            What::Piece(_) => {
                self.edit.ask = self.note_of(id).map(EditAsk::ShowNote);
                self.rebuild()
            }
            What::Field => match self.doc.marks.fields.iter().position(|f| f.id == id) {
                Some(i) => self.field_click(i),
                None => Ok(()),
            },
            What::Signature => self.signature_click(id),
        }
    }

    /// A key while something is picked; `false`: it is not one of these.
    pub(crate) fn hold_key(&mut self, key: Key, m: Modifiers) -> Result<bool, UiError> {
        let ready = self.edit.held.is_some() && self.edit.tool == Tool::Select;
        if !ready || m.ctrl || m.alt || m.meta || self.key_context().typing {
            return Ok(false);
        }
        let far = if m.shift { FINE } else { STEP };
        let step = match key {
            Key::ArrowUp => (0.0, -far),
            Key::ArrowDown => (0.0, far),
            Key::ArrowLeft => (-far, 0.0), // physical
            Key::ArrowRight => (far, 0.0), // physical
            Key::Char('+' | '=') => return self.hold_size(1).map(|()| true),
            Key::Char('-') => return self.hold_size(-1).map(|()| true),
            Key::Delete => return self.hold_delete().map(|()| true),
            Key::Escape => {
                self.hold_none();
                return self.rebuild().map(|()| true);
            }
            _ => return Ok(false),
        };
        let (by, size) = (on_page(step, self.view.rot), self.held_page_size());
        if let (Some(h), Some(size)) = (self.edit.held.as_mut(), size) {
            if !h.movable() {
                return Ok(false);
            }
            h.rect = moved(h.rect, by, size);
            self.place_held();
            self.draw()?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: (f32, f32) = (200.0, 100.0);

    #[test]
    fn a_moved_box_stays_on_the_page() {
        let r = [20.0, 20.0, 60.0, 40.0];
        assert_eq!(moved(r, (10.0, 5.0), PAGE), [30.0, 25.0, 70.0, 45.0]);
        assert_eq!(moved(r, (999.0, -999.0), PAGE), [160.0, 0.0, 200.0, 20.0]);
        // larger than the page: it may slide as far as it covers the page
        let wide = [0.0, 0.0, 300.0, 50.0];
        assert_eq!(moved(wide, (50.0, 0.0), PAGE)[0], 0.0);
        assert_eq!(moved(wide, (-500.0, 0.0), PAGE)[0], -100.0);
    }

    #[test]
    fn a_corner_keeps_the_opposite_one_and_the_ratio() {
        let r = [20.0, 20.0, 60.0, 40.0];
        let near = |a: Box4, b: Box4| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01);
        // the upper corner with the larger x, pulled out by half: 40 × 20 becomes 60 × 30
        let out = sized(r, (true, true), (80.0, 41.0), PAGE, true);
        assert!(near(out, [20.0, 20.0, 80.0, 50.0]), "{out:?}");
        // free: each side by itself
        let free = sized(r, (true, true), (80.0, 41.0), PAGE, false);
        assert!(near(free, [20.0, 20.0, 80.0, 41.0]), "{free:?}");
        // the other corner: the far one stays
        let low = sized(r, (false, false), (40.0, 30.0), PAGE, true);
        assert!(near(low, [40.0, 30.0, 60.0, 40.0]), "{low:?}");
        // not beyond the page, not to nothing, not turned over
        let most = sized(r, (true, true), (999.0, 999.0), PAGE, true);
        assert!(near(most, [20.0, 20.0, 180.0, 100.0]), "{most:?}");
        let least = sized(r, (true, true), (-50.0, -50.0), PAGE, true);
        assert!(near(least, [20.0, 20.0, 28.0, 24.0]), "{least:?}");
        let least = sized(r, (true, false), (-50.0, 90.0), PAGE, false);
        assert!(near(least, [20.0, 32.0, 28.0, 40.0]), "{least:?}");
    }

    #[test]
    fn growing_goes_from_the_middle_and_ends_at_the_page() {
        let r = [20.0, 20.0, 60.0, 40.0];
        assert_eq!(grown(r, 1.5, PAGE), [10.0, 15.0, 70.0, 45.0]);
        let mut big = r;
        for _ in 0..60 {
            big = grown(big, GROW, PAGE);
        }
        assert!(big[2] - big[0] <= 200.01 && big[0] >= -0.01 && big[3] <= 100.01);
        let mut small = r;
        for _ in 0..60 {
            small = grown(small, 1.0 / GROW, PAGE);
        }
        assert!((small[2] - small[0] - MIN_SIDE).abs() < 0.01, "{small:?}");
    }

    #[test]
    fn an_arrow_moves_as_the_screen_shows_it() {
        use crate::state::page_to_px;
        let step = (6.0, 3.0);
        for rot in [Rot::None, Rot::Cw, Rot::Half, Rot::Ccw] {
            let by = on_page(step, rot);
            let from = page_to_px((50.0, 50.0), PAGE, 1.0, rot);
            let to = page_to_px((50.0 + by.0, 50.0 + by.1), PAGE, 1.0, rot);
            assert_eq!((to.0 - from.0, to.1 - from.1), step, "{rot:?}");
        }
    }
}
