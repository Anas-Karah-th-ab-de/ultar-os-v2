//! Sharp pictures at a strong zoom: a page picture has at most `MAX_PAGE_PIXELS`, beyond that
//! it is stretched. The part of the page that is on the screen is then drawn again in tiles of
//! [`TILE`] pixels at the full scale and laid over the stretched picture as they arrive. Only
//! as many are asked for as [`BUDGET`] holds, those nearest the middle of the window first.

use crate::state::{rect_to_px, Rot};
use crate::worker::MAX_PAGE_PIXELS;
use std::collections::VecDeque;
use std::sync::Arc;
use ultar_office::pdf::PageImage;

/// Edge of a tile in pixels.
pub const TILE: u32 = 1024;
/// Most tiles kept: 36 MB beside the page pictures (the manifest allows 120 MB).
pub const BUDGET: usize = 9;

/// One tile: the page, its scale (bits, so equal means equal) and its place in the grid of
/// the page as it stands in the file (not turned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    pub page: usize,
    scale: u32,
    pub col: u32,
    pub row: u32,
}

impl Tile {
    pub fn scale(&self) -> f32 {
        f32::from_bits(self.scale)
    }

    /// Where it lies on the page of `size` points at its scale: x, y, width, height in
    /// pixels, from the upper left.
    pub fn area(&self, size: (f32, f32)) -> (u32, u32, u32, u32) {
        let (w, h) = pixels(size, self.scale());
        let (x, y) = (self.col * TILE, self.row * TILE);
        let edge = |all: u32, at: u32| all.saturating_sub(at).min(TILE);
        (x, y, edge(w, x), edge(h, y))
    }

    /// The same on the shown page, which may be turned: left, top, right, bottom.
    pub fn shown(&self, size: (f32, f32), rot: Rot) -> (f32, f32, f32, f32) {
        let s = self.scale();
        let (x, y, w, h) = self.area(size);
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let up = |y: f32| size.1 - y / s;
        rect_to_px((x / s, up(y + h), (x + w) / s, up(y)), size, s, rot)
    }
}

fn pixels(size: (f32, f32), scale: f32) -> (u32, u32) {
    let px = |v: f32| (v * scale).round().max(1.0) as u32;
    (px(size.0), px(size.1))
}

/// Whether a page of `size` points is drawn smaller than it is shown at `scale`.
pub fn needed(size: (f32, f32), scale: f32) -> bool {
    size.0 * scale * size.1 * scale > MAX_PAGE_PIXELS
}

/// The tiles of `page` that touch the window, nearest its middle first. The page's upper left
/// corner is at `at` in the window of `window` pixels.
pub fn seen(
    page: usize,
    size: (f32, f32),
    (scale, rot): (f32, Rot),
    at: (f32, f32),
    window: (f32, f32),
) -> Vec<Tile> {
    let (w, h) = pixels(size, scale);
    let mut found: Vec<(f32, Tile)> = Vec::new();
    for row in 0..h.div_ceil(TILE) {
        for col in 0..w.div_ceil(TILE) {
            let scale = scale.to_bits();
            let tile = Tile {
                page,
                scale,
                col,
                row,
            };
            let (l, t, r, b) = tile.shown(size, rot);
            let (l, t, r, b) = (l + at.0, t + at.1, r + at.0, b + at.1);
            if r <= 0.0 || b <= 0.0 || l >= window.0 || t >= window.1 {
                continue;
            }
            let (dx, dy) = (l + r - window.0, t + b - window.1);
            found.push((dx.hypot(dy), tile));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, t)| t).collect()
}

/// The tiles that were drawn, the least recently wanted go first.
#[derive(Default)]
pub struct Tiles {
    kept: VecDeque<(Tile, Arc<PageImage>)>,
}

impl Tiles {
    pub fn insert(&mut self, tile: Tile, img: Arc<PageImage>) {
        self.kept.retain(|(t, _)| *t != tile);
        self.kept.push_back((tile, img));
        while self.kept.len() > BUDGET {
            self.kept.pop_front();
        }
    }

    pub fn has(&self, tile: Tile) -> bool {
        self.kept.iter().any(|(t, _)| *t == tile)
    }

    /// `wanted` are in use: they go last.
    pub fn touch(&mut self, wanted: &[Tile]) {
        let used = self.kept.make_contiguous();
        used.sort_by_key(|(t, _)| wanted.contains(t));
    }

    /// The tiles of `page` at `scale`.
    pub fn of(&self, page: usize, scale: f32) -> impl Iterator<Item = &(Tile, Arc<PageImage>)> {
        let scale = scale.to_bits();
        let mine = move |t: &Tile| t.page == page && t.scale == scale;
        self.kept.iter().filter(move |(t, _)| mine(t))
    }

    pub fn bytes(&self) -> usize {
        self.kept.iter().map(|(_, i)| i.rgba.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f32, f32) = (595.0, 842.0);

    #[test]
    fn the_tiles_cover_the_page_without_gaps_in_every_turn() {
        for rot in [Rot::None, Rot::Cw, Rot::Half, Rot::Ccw] {
            let all = seen(0, A4, (4.0, rot), (0.0, 0.0), (9000.0, 9000.0));
            assert_eq!(all.len(), 12, "2380 × 3368 pixels");
            let area: f32 = all
                .iter()
                .map(|t| t.shown(A4, rot))
                .map(|(l, t, r, b)| (r - l) * (b - t))
                .sum();
            assert!((area - 2380.0 * 3368.0).abs() < 100.0, "{rot:?} {area}");
        }
    }

    #[test]
    fn only_what_the_window_shows_is_asked_for_the_middle_first() {
        let place = (4.0, Rot::None);
        let some = seen(3, A4, place, (-1100.0, -1100.0), (800.0, 600.0));
        assert_eq!(some.len(), 1, "inside one tile");
        assert_eq!((some[0].col, some[0].row, some[0].page), (1, 1, 3));
        let four = seen(3, A4, place, (-700.0, -900.0), (800.0, 600.0));
        assert_eq!(four.len(), 4);
        assert_eq!((four[0].col, four[0].row), (1, 1));
        assert!(!needed(A4, 2.8) && needed(A4, 3.0));
    }

    #[test]
    fn the_store_keeps_the_tiles_in_use() {
        let img = || {
            Arc::new(PageImage {
                w: 1,
                h: 1,
                rgba: vec![0; 4],
            })
        };
        let all = seen(0, A4, (4.0, Rot::None), (0.0, 0.0), (9000.0, 9000.0));
        let mut kept = Tiles::default();
        for t in &all[..BUDGET] {
            kept.insert(*t, img());
        }
        kept.touch(&all[..1]);
        kept.insert(all[BUDGET], img());
        assert!(kept.has(all[0]) && !kept.has(all[1]));
        assert_eq!(kept.of(0, 4.0).count(), BUDGET);
        assert_eq!(kept.of(0, 3.0).count(), 0);
        assert_eq!(kept.bytes(), BUDGET * 4);
    }
}
