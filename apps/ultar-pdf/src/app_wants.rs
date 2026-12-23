//! What the reader asks of the render worker for the current view: pictures, sharp parts,
//! texts and thumbnails, no more than the caches hold.

use crate::app::App;
use crate::doc::DocState;
use crate::state::page_display;

impl App {
    /// Tells the worker what the view needs: the visible pages first (the middle one first),
    /// then the neighbours; texts of the visible pages; thumbnails of the panel.
    pub(crate) fn update_wants(&mut self) {
        if self.doc.state != DocState::Open {
            return;
        }
        let (_, vh) = self.view_px();
        let vis = self.view.layout.visible(self.view.scroll, vh);
        let mid = self
            .view
            .layout
            .page_at(self.view.scroll, vh)
            .unwrap_or(self.view.page);
        let mut order: Vec<usize> = vis.clone().collect();
        order.sort_by_key(|p| p.abs_diff(mid));
        let n = self.doc.sizes.len();
        let mut texts = order.clone();
        for p in [vis.end, vis.start.wrapping_sub(1)] {
            if p < n {
                order.push(p);
            }
        }
        if let Some(p) = self.pick.copy_page.filter(|p| *p < n) {
            texts.push(p);
        }
        // Ask only for what the cache can hold together: at a high zoom a picture is big, and
        // asking for more than fits would render pages that are thrown out again at once.
        let mut room = crate::doc::PAGE_BUDGET;
        let mut renders: Vec<(usize, f32)> = Vec::new();
        for p in order {
            let bytes = self.picture_bytes(p);
            if renders.is_empty() || bytes <= room {
                room = room.saturating_sub(bytes);
                renders.push((p, self.view.scale));
            }
        }
        let thumbs = self.wanted_thumbs();
        let tiles = self.wanted_tiles(vis);
        self.doc.want(renders, tiles, texts, thumbs);
    }

    /// The sharp parts of the visible pages, as many as are kept.
    fn wanted_tiles(&mut self, visible: std::ops::Range<usize>) -> Vec<crate::tiles::Tile> {
        let window = self.view_px();
        let v = &self.view;
        let mut all = Vec::new();
        for page in visible {
            let (size, row) = (self.doc.sizes.get(page), v.layout.rows.get(page));
            let (Some(&size), Some(row)) = (size, row) else {
                continue;
            };
            if crate::tiles::needed(size, v.scale) {
                let at = (
                    v.layout.origin_x(page, window.0, v.scroll_x),
                    row.y - v.scroll,
                );
                all.extend(crate::tiles::seen(page, size, (v.scale, v.rot), at, window));
            }
        }
        all.truncate(crate::tiles::BUDGET);
        all
    }

    /// The bytes the picture of `page` takes in the cache at the current scale (the worker draws
    /// at most `MAX_PAGE_PIXELS`, the window stretches the picture beyond that).
    fn picture_bytes(&self, page: usize) -> usize {
        let size = self.doc.sizes.get(page).copied().unwrap_or((595.0, 842.0));
        let (w, h) = page_display(size.0, size.1, self.view.rot);
        let pixels = (w * self.view.scale) * (h * self.view.scale);
        (pixels.min(crate::worker::MAX_PAGE_PIXELS) as usize).saturating_mul(4)
    }
}
