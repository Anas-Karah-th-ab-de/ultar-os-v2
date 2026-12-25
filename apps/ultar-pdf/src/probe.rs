//! What the outside may look at without touching the reader's insides: where the parts of the
//! window are, where the search stands. Used by the window tests and the helper's read-back.

use crate::app::App;
use crate::state::rect_to_px;
use ultar_ui::geom::{Point, Rect};

impl App {
    /// The page area in logical pixels (after layout).
    pub fn page_area(&mut self) -> Option<Rect> {
        self.ui.layout();
        self.nodes.page.and_then(|n| self.ui.rect(n))
    }

    /// The thumbnail or outline area of the start-side panel (wide windows only).
    pub fn panel_area(&mut self) -> Option<Rect> {
        self.ui.layout();
        let node = self.nodes.side.thumbs.or(self.nodes.side.outline)?;
        self.ui.rect(node)
    }

    /// The search field (while the search bar is open).
    pub fn search_area(&mut self) -> Option<Rect> {
        self.ui.layout();
        self.nodes.finder.search_field.and_then(|n| self.ui.rect(n))
    }

    /// The shown hit as (position from 1, total), when there is one.
    pub fn hit_position(&self) -> Option<(usize, usize)> {
        Some((self.find.hits.position()? + 1, self.find.hits.count()))
    }

    /// The whole document has been searched.
    pub fn search_done(&self) -> bool {
        self.find.hits.done()
    }

    /// The search bar is open.
    pub fn search_open(&self) -> bool {
        self.find.open
    }

    /// The text selected on its page, as `(page, first word, last word)`.
    pub fn selection_range(&self) -> Option<(usize, usize, usize)> {
        self.pick.selection.map(|s| (s.page, s.first, s.last))
    }

    /// The middle of word `word` of `page` in window pixels, when its text is loaded and its
    /// page has a place in the layout (it may be scrolled out of view).
    pub fn word_point(&mut self, page: usize, word: usize) -> Option<Point> {
        let text = self.doc.text(page)?;
        let w = text.words.get(word)?;
        let size = self.doc.sizes.get(page).copied()?;
        let row = self.view.layout.rows.get(page).copied()?;
        let (l, t, r, b) = rect_to_px(
            (w.x0, w.y0, w.x1, w.y1),
            size,
            self.view.scale,
            self.view.rot,
        );
        let (vw, _) = self.view_px();
        let x0 = (self.view.layout.content_w.max(vw) - row.w) / 2.0 - self.view.scroll_x;
        let s = self.ui.env().scale;
        let area = self.page_area()?;
        Some(Point {
            x: area.x + (x0 + (l + r) / 2.0) / s,
            y: area.y + (row.y - self.view.scroll + (t + b) / 2.0) / s,
        })
    }

    /// The page number field gets the keyboard (as a click into it would).
    pub fn focus_page_field(&mut self) -> Result<(), ultar_ui::ui::UiError> {
        match self.nodes.bar.page_field {
            Some(f) => self.ui.focus(f),
            None => Ok(()),
        }
    }

    /// An open question (the open dialog, the password dialog) is on screen.
    pub fn asking(&self) -> bool {
        self.ask.is_some()
    }

    /// A question of the editing (a note's text, a field's value, a note, leaving) is open.
    pub fn edit_asking(&self) -> bool {
        self.edit.ask.is_some()
    }

    /// The document's bytes with the changes so far (`None`: nothing changed).
    pub fn edited(&self) -> Option<std::sync::Arc<Vec<u8>>> {
        self.edit.bytes.clone()
    }

    /// There are changes that are not saved.
    pub fn unsaved(&self) -> bool {
        self.edit.dirty()
    }

    /// A change is being written.
    pub fn editing_busy(&self) -> bool {
        self.edit.busy()
    }

    /// The edit bar's message (a key).
    pub fn edit_status(&self) -> Option<&'static str> {
        self.saving_said().or(self.edit.status)
    }

    /// The print dialog's message (a key).
    pub fn print_status(&self) -> Option<&'static str> {
        self.system.print.status()
    }

    /// The print dialog is open; a step of it is under way.
    pub fn printing(&self) -> (bool, bool) {
        (self.system.print.is_open(), self.system.print.busy())
    }

    /// The strokes of a signature being drawn.
    pub fn ink_strokes(&self) -> usize {
        self.edit.drawn.ink.len()
    }

    /// The boxes marked to be blacked out, each on its page.
    pub fn black_boxes(&self) -> &[(usize, [f32; 4])] {
        &self.edit.drawn.black
    }

    /// Night mode is on.
    pub fn night(&self) -> bool {
        self.edit.night
    }

    /// The middle of a page rectangle (x0, y0, x1, y1 in page points) in window pixels.
    pub fn rect_point(&mut self, page: usize, r: [f32; 4]) -> Option<Point> {
        let r = self.rect_area(page, r)?;
        Some(Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    /// The box of what is picked on its page, and whether it is being dragged.
    pub fn held(&self) -> Option<(usize, [f32; 4], bool)> {
        let h = self.edit.held.as_ref()?;
        Some((h.page, h.rect, h.grab.is_some_and(|g| g.moved)))
    }

    /// A page rectangle in window pixels.
    pub fn rect_area(&mut self, page: usize, r: [f32; 4]) -> Option<Rect> {
        let size = self.doc.sizes.get(page).copied()?;
        let row = self.view.layout.rows.get(page).copied()?;
        let (l, t, rr, b) = rect_to_px(
            (r[0], r[1], r[2], r[3]),
            size,
            self.view.scale,
            self.view.rot,
        );
        let (vw, _) = self.view_px();
        let x0 = self.view.layout.origin_x(page, vw, self.view.scroll_x);
        let s = self.ui.env().scale;
        let area = self.page_area()?;
        Some(Rect::new(
            area.x + (x0 + l) / s,
            area.y + (row.y - self.view.scroll + t) / s,
            (rr - l) / s,
            (b - t) / s,
        ))
    }
}
