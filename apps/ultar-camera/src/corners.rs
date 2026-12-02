//! The corners of the sheet moved by hand: grab the nearest corner, drag it, and the outline
//! follows - as long as it stays a sheet (corners in order, no side collapsed).

use crate::scan::Quad;

/// Shortest side an outline may get, in pixels of the picture.
const MIN_SIDE: f32 = 24.0;

/// An outline to start from when none was found: the picture with a margin.
pub fn start(w: u32, h: u32) -> Quad {
    let (w, h) = (w as f32, h as f32);
    let (mx, my) = (w * 0.12, h * 0.12);
    Quad([(mx, my), (w - mx, my), (w - mx, h - my), (mx, h - my)])
}

/// The corner of `quad` nearest to `p`, when it is within `reach`.
pub fn nearest(quad: &Quad, p: (f32, f32), reach: f32) -> Option<usize> {
    let far = |c: (f32, f32)| ((c.0 - p.0).powi(2) + (c.1 - p.1).powi(2)).sqrt();
    let (at, dist) = (0..4)
        .map(|i| (i, far(quad.0[i])))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (dist <= reach).then_some(at)
}

/// `quad` with corner `at` moved to `p` (kept inside a picture of `size`); unchanged when the
/// outline would stop being a sheet.
pub fn moved(quad: &Quad, at: usize, p: (f32, f32), size: (u32, u32)) -> Quad {
    let mut next = *quad;
    let (mx, my) = ((size.0.max(1) - 1) as f32, (size.1.max(1) - 1) as f32);
    next.0[at % 4] = (p.0.clamp(0.0, mx), p.1.clamp(0.0, my));
    let fine = next.convex() && (0..4).all(|i| next.side(i) >= MIN_SIDE);
    if fine {
        next
    } else {
        *quad
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_corner_is_grabbed_within_reach() {
        let q = start(1000, 500);
        assert_eq!(q.0[0], (120.0, 60.0));
        assert_eq!(nearest(&q, (130.0, 70.0), 30.0), Some(0));
        assert_eq!(nearest(&q, (870.0, 445.0), 30.0), Some(2));
        assert_eq!(nearest(&q, (500.0, 250.0), 30.0), None);
    }

    #[test]
    fn a_corner_follows_the_pointer_but_the_outline_stays_a_sheet() {
        let q = start(1000, 500);
        let m = moved(&q, 0, (40.0, 20.0), (1000, 500));
        assert_eq!(m.0[0], (40.0, 20.0));
        assert_eq!(m.0[1], q.0[1], "the others stay");
        let out = moved(&q, 1, (5000.0, -50.0), (1000, 500));
        assert_eq!(out.0[1], (999.0, 0.0), "kept in the picture");
        // dragged across the opposite corner: refused
        assert_eq!(moved(&q, 0, (950.0, 480.0), (1000, 500)), q);
        // dragged onto its neighbour: refused
        assert_eq!(moved(&q, 0, (875.0, 62.0), (1000, 500)), q);
    }
}
