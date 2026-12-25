//! The document in the window: the layout for its size and zoom, the part that is scrolled to
//! and its drawing (of [`App`]).

use crate::app::App;
use crate::dialogs::Ask;
use crate::layout::{build, Geo, Layout};
use crate::paint::{paper_x, Marks}; // physical
use ultar_ui::ui::UiError;

impl App {
    /// The size of the document area in device pixels.
    pub(crate) fn view_size(&mut self) -> (f32, f32) {
        self.ui.layout();
        let s = self.ui.env().scale;
        self.nodes
            .text
            .and_then(|n| self.ui.rect(n))
            .map_or((800.0, 600.0), |r| {
                ((r.w * s).round().max(1.0), (r.h * s).round().max(1.0))
            })
    }

    pub(crate) fn lay_line_h(&self) -> f32 {
        self.lay
            .as_ref()
            .and_then(|l| l.placed.first())
            .map_or(20.0, |p| p.line().h)
    }

    /// Lays the document out again if it, the zoom or the width changed.
    pub(crate) fn ensure_layout(&mut self) {
        let (w, _) = self.view_size();
        let geo = Geo {
            page_view: self.doc.page_view,
            view_w: w,
            scale: self.ui.env().scale,
            zoom: self.doc.zoom,
        };
        let key = (self.doc.revision(), geo);
        if self.lay.is_some() && self.memo.lay_key == Some(key) {
            return;
        }
        self.lay = Some(build(
            &self.doc.document,
            &geo,
            &mut self.artist.eng,
            &mut self.memo.cache,
        ));
        self.memo.lay_key = Some(key);
    }

    pub(crate) fn clamp_scroll(&mut self) {
        let (w, h) = self.view_size();
        let Some(lay) = &self.lay else {
            return;
        };
        let max_y = (lay.height - h).max(0.0);
        let max_x = (lay.paper_w - w).max(0.0);
        self.scroll = (
            self.scroll.0.clamp(0.0, max_x),
            self.scroll.1.clamp(0.0, max_y),
        );
    }

    /// The caret stood in sight while the window was `more` points higher.
    pub(crate) fn caret_seen(&mut self, more: f32) -> bool {
        self.ensure_layout();
        let end = self.scroll.1 + self.view_size().1 + more * self.ui.env().scale;
        let caret = self.lay.as_ref().and_then(|l| l.caret(&self.doc.cursor));
        caret.is_some_and(|c| c.y >= self.scroll.1 && c.y + c.h <= end)
    }

    /// Scrolls so that the caret is in view.
    pub(crate) fn reveal(&mut self) {
        self.ensure_layout();
        let (w, h) = self.view_size();
        let Some(c) = self.lay.as_ref().and_then(|l| l.caret(&self.doc.cursor)) else {
            return;
        };
        let margin = (self.lay_line_h() * 1.5).min(h / 4.0);
        if c.y < self.scroll.1 + margin {
            self.scroll.1 = c.y - margin;
        } else if c.y + c.h > self.scroll.1 + h - margin {
            self.scroll.1 = c.y + c.h - h + margin;
        }
        if c.x < self.scroll.0 + 8.0 {
            self.scroll.0 = c.x - 8.0;
        } else if c.x > self.scroll.0 + w - 8.0 {
            self.scroll.0 = c.x - w + 8.0;
        }
        self.clamp_scroll();
    }

    fn marks(&self, lay: &Layout) -> Marks {
        let mut m = Marks {
            caret: lay.caret(&self.doc.cursor),
            ..Marks::default()
        };
        if let Some((a, b)) = self.doc.selection() {
            m.selection = lay.selection_rects(&a, &b);
        }
        if self.ask == Some(Ask::Find) {
            for (i, (a, b, current)) in self.find.marks().take(400).enumerate() {
                let rects = lay.selection_rects(&a, &b);
                if current {
                    m.current = rects.first().copied();
                } else {
                    m.found.extend(rects);
                }
                let _ = i;
            }
        }
        m
    }

    /// Draws the visible part of the document into the picture.
    pub fn draw(&mut self) -> Result<(), UiError> {
        let Some(node) = self.nodes.text else {
            return Ok(());
        };
        self.ensure_layout();
        self.clamp_scroll();
        let (w, h) = self.view_size();
        let Some(lay) = self.lay.take() else {
            return Ok(());
        };
        let marks = self.marks(&lay);
        let label = self.ui.translator().t("doc.picture.shown").into_owned();
        let frame = self.artist.render(
            &self.doc.document,
            &lay,
            (w as u32, h as u32),
            self.scroll,
            self.ui.env(),
            &marks,
            &label,
        );
        let said = self.said(&lay, (w, h));
        self.lay = Some(lay);
        self.ui.set_picture_text(node, Some(said))?;
        self.ui
            .set_picture(node, frame.map_err(|_| UiError::InvalidSize)?)
    }

    /// The paper's left edge in the view (for tests and hit testing).
    pub fn paper_x(&mut self) -> f32 {
        self.ensure_layout();
        let (w, _) = self.view_size();
        self.lay
            .as_ref()
            .map_or(0.0, |l| paper_x(l, w, self.scroll.0)) // physical
    }
}
