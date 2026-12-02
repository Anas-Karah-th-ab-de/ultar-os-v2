//! Finding the sheet: a document is the largest bright area of the picture (paper on a darker
//! table). The picture is shrunk, split into bright and dark at the threshold that separates the
//! two best (Otsu), and the corners of the largest bright area are the sheet's corners.
//! A dark document on a bright table, or a sheet that leaves the picture, is not found: the
//! page is then the whole picture.

use crate::frame::Frame;

/// Width of the shrunk picture the search works on.
const SMALL: u32 = 160;
/// Smallest and largest share of the picture a sheet covers.
const SHARE: (f32, f32) = (0.12, 0.97);
/// Shortest side of a sheet, as a share of the picture's shorter side.
const MIN_SIDE: f32 = 0.2;

/// The four corners of a sheet in the picture's pixels: top start, top end, bottom end,
/// bottom start (clockwise from the top left of the picture).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quad(pub [(f32, f32); 4]);

impl Quad {
    /// The whole picture.
    pub fn whole(w: u32, h: u32) -> Quad {
        let (w, h) = ((w.max(1) - 1) as f32, (h.max(1) - 1) as f32);
        Quad([(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)])
    }

    /// Length of side `i` (0: top, 1: right, 2: bottom, 3: left).
    pub fn side(&self, i: usize) -> f32 {
        let (a, b) = (self.0[i % 4], self.0[(i + 1) % 4]);
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }

    /// Whether the corners go around once without crossing.
    pub fn convex(&self) -> bool {
        (0..4).all(|i| {
            let (a, b, c) = (self.0[i], self.0[(i + 1) % 4], self.0[(i + 2) % 4]);
            (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0) > 0.0
        })
    }
}

/// The picture shrunk to brightness values: (width, height, step, values).
fn shrink(frame: &Frame) -> (usize, usize, usize, Vec<u8>) {
    let step = (frame.w / SMALL).max(1) as usize;
    let (w, h) = (frame.w as usize / step, frame.h as usize / step);
    let mut small = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let i = (y * step * frame.w as usize + x * step) * 3;
            small.push(crate::frame::luma(&frame.rgb[i..i + 3]));
        }
    }
    (w, h, step, small)
}

/// The brightness that separates dark and bright best (Otsu).
pub fn threshold(values: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for v in values {
        hist[usize::from(*v)] += 1;
    }
    let total = values.len() as f64;
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, n)| i as f64 * *n as f64)
        .sum();
    let (mut below, mut sum_below, mut best, mut at) = (0.0, 0.0, 0.0, 127u8);
    for (i, n) in hist.iter().enumerate() {
        below += *n as f64;
        sum_below += i as f64 * *n as f64;
        let above = total - below;
        if below == 0.0 || above == 0.0 {
            continue;
        }
        let diff = sum_below / below - (sum - sum_below) / above;
        let between = below * above * diff * diff;
        if between > best {
            best = between;
            at = i as u8;
        }
    }
    at
}

/// The pixels of the largest connected bright area (4 neighbours).
fn largest(w: usize, h: usize, bright: &[bool]) -> Vec<usize> {
    let mut seen = vec![false; w * h];
    let mut best: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if !bright[start] || seen[start] {
            continue;
        }
        let mut area = vec![start];
        seen[start] = true;
        let mut next = 0;
        while next < area.len() {
            let p = area[next];
            next += 1;
            let (x, y) = (p % w, p / w);
            let around = [
                (x > 0).then(|| p - 1),
                (x + 1 < w).then(|| p + 1),
                (y > 0).then(|| p - w),
                (y + 1 < h).then(|| p + w),
            ];
            for q in around.into_iter().flatten() {
                if bright[q] && !seen[q] {
                    seen[q] = true;
                    area.push(q);
                }
            }
        }
        if area.len() > best.len() {
            best = area;
        }
    }
    best
}

/// The sheet in the picture; `None` when no area looks like one.
pub fn detect(frame: &Frame) -> Option<Quad> {
    let (w, h, step, small) = shrink(frame);
    if w < 8 || h < 8 {
        return None;
    }
    let cut = threshold(&small);
    let bright: Vec<bool> = small.iter().map(|v| *v > cut).collect();
    let area = largest(w, h, &bright);
    let share = area.len() as f32 / (w * h) as f32;
    if share < SHARE.0 || share > SHARE.1 {
        return None;
    }
    // the corners: the pixels farthest along the two diagonals
    let key = |p: usize, sign: i64| (p % w) as i64 + sign * (p / w) as i64;
    let top_start = area.iter().copied().min_by_key(|p| key(*p, 1))?;
    let bottom_end = area.iter().copied().max_by_key(|p| key(*p, 1))?;
    let top_end = area.iter().copied().max_by_key(|p| key(*p, -1))?;
    let bottom_start = area.iter().copied().min_by_key(|p| key(*p, -1))?;
    let full = |p: usize| (((p % w) * step) as f32, ((p / w) * step) as f32);
    let quad = Quad([
        full(top_start),
        full(top_end),
        full(bottom_end),
        full(bottom_start),
    ]);
    let short = frame.w.min(frame.h) as f32 * MIN_SIDE;
    let sides = (0..4).all(|i| quad.side(i) >= short);
    (sides && quad.convex()).then_some(quad)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::*;

    /// A dark table with a bright sheet whose corners are `q`.
    pub fn table(w: u32, h: u32, q: [(f32, f32); 4]) -> Frame {
        let quad = Quad(q);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                let p = (x as f32, y as f32);
                let inside = (0..4).all(|i| {
                    let (a, b) = (quad.0[i], quad.0[(i + 1) % 4]);
                    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) >= 0.0
                });
                let v = if inside { 230 } else { 40 };
                rgb.extend_from_slice(&[v, v, v]);
            }
        }
        Frame::new(w, h, rgb).unwrap()
    }

    #[test]
    fn a_tilted_sheet_is_found_at_its_corners() {
        let corners = [(120.0, 60.0), (520.0, 90.0), (500.0, 400.0), (90.0, 380.0)];
        let quad = detect(&table(640, 480, corners)).unwrap();
        for (found, real) in quad.0.iter().zip(corners) {
            let far = (found.0 - real.0).abs().max((found.1 - real.1).abs());
            assert!(far <= 10.0, "{found:?} is not {real:?}");
        }
        assert!(quad.convex());
    }

    #[test]
    fn nothing_is_found_without_a_sheet() {
        let dark = Frame::new(320, 240, vec![30; 320 * 240 * 3]).unwrap();
        assert_eq!(detect(&dark), None);
        let speck = [(10.0, 10.0), (30.0, 10.0), (30.0, 30.0), (10.0, 30.0)];
        assert_eq!(detect(&table(640, 480, speck)), None, "too small");
        assert_eq!(detect(&Frame::new(4, 4, vec![0; 48]).unwrap()), None);
    }

    #[test]
    fn the_threshold_lies_between_dark_and_bright() {
        let mut values = vec![20u8; 500];
        values.extend(vec![220u8; 300]);
        let cut = threshold(&values);
        assert!((20..220).contains(&cut), "{cut}");
        assert!(Quad::whole(10, 10).convex());
        assert_eq!(Quad::whole(11, 5).side(0), 10.0);
    }
}
