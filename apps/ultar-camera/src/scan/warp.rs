//! Straightening: the four corners of the sheet become the four corners of a rectangle. The
//! mapping (a projective transformation) is solved from the corner pairs; every pixel of the
//! page takes its colour from the place it has in the camera's picture.

use super::Quad;
use crate::frame::Frame;

/// Longest side of a page in pixels.
const MAX_PAGE: f32 = 2400.0;

/// Solves the 8 unknowns of the mapping page -> picture from the four corner pairs.
fn mapping(quad: &Quad, w: f32, h: f32) -> Option<[f64; 8]> {
    let page = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let mut m = [[0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = (f64::from(page[i].0), f64::from(page[i].1));
        let (u, v) = (f64::from(quad.0[i].0), f64::from(quad.0[i].1));
        m[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for col in 0..8 {
        let pivot = (col..8).max_by(|a, b| m[*a][col].abs().total_cmp(&m[*b][col].abs()))?;
        if m[pivot][col].abs() < 1e-9 {
            return None;
        }
        m.swap(col, pivot);
        for row in 0..8 {
            if row != col {
                let f = m[row][col] / m[col][col];
                let from = m[col];
                for (to, from) in m[row].iter_mut().zip(from).skip(col) {
                    *to -= f * from;
                }
            }
        }
    }
    let mut out = [0f64; 8];
    for (i, o) in out.iter_mut().enumerate() {
        *o = m[i][8] / m[i][i];
    }
    Some(out)
}

/// Where a page that was made straight lies on the picture it was cut from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plane {
    /// From the page to the picture, and back.
    to: [f64; 9],
    back: [f64; 9],
}

fn through(m: &[f64; 9], p: (f32, f32)) -> (f32, f32) {
    let (x, y) = (f64::from(p.0), f64::from(p.1));
    let z = m[6] * x + m[7] * y + m[8];
    let (u, v) = (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]);
    ((u / z) as f32, (v / z) as f32)
}

impl Plane {
    /// The page is the picture itself.
    pub const WHOLE: Plane = Plane {
        to: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        back: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };

    /// Of the page [`warp`] makes of the sheet `quad` (`None`: it makes none).
    pub fn of(quad: &Quad) -> Option<Plane> {
        let (w, h) = size(quad)?;
        let [a, b, c, d, e, f, g, h] = mapping(quad, w - 1.0, h - 1.0)?;
        // (back it goes through the adjugate: a factor falls out in the division)
        let back = [
            e - f * h,
            c * h - b,
            b * f - c * e,
            f * g - d,
            a - c * g,
            c * d - a * f,
            d * h - e * g,
            b * g - a * h,
            a * e - b * d,
        ];
        let to = [a, b, c, d, e, f, g, h, 1.0];
        Some(Plane { to, back })
    }

    /// The place on the picture of the place `p` on the page.
    pub fn on(&self, p: (f32, f32)) -> (f32, f32) {
        through(&self.to, p)
    }

    /// The place on the page of the place `p` on the picture.
    pub fn under(&self, p: (f32, f32)) -> (f32, f32) {
        through(&self.back, p)
    }
}

/// Width and height of the page the sheet `quad` becomes; `None` for corners that span no area.
fn size(quad: &Quad) -> Option<(f32, f32)> {
    // corners are pixel centres: a side of length n spans n + 1 pixels
    let w = quad.side(0).max(quad.side(2)) + 1.0;
    let h = quad.side(1).max(quad.side(3)) + 1.0;
    let shrink = (MAX_PAGE / w.max(h)).min(1.0);
    (w >= 3.0 && h >= 3.0).then(|| ((w * shrink).round(), (h * shrink).round()))
}

/// The colour of the picture at a place between pixels (the four around it, weighted).
fn sample(frame: &Frame, u: f64, v: f64) -> [u8; 3] {
    let (mx, my) = (f64::from(frame.w - 1), f64::from(frame.h - 1));
    let (u, v) = (u.clamp(0.0, mx), v.clamp(0.0, my));
    let (x0, y0) = (u as u32, v as u32);
    let (x1, y1) = ((x0 + 1).min(frame.w - 1), (y0 + 1).min(frame.h - 1));
    let (tx, ty) = (u - f64::from(x0), v - f64::from(y0));
    let (a, b, c, d) = (
        frame.at(x0, y0),
        frame.at(x1, y0),
        frame.at(x0, y1),
        frame.at(x1, y1),
    );
    let mut out = [0u8; 3];
    for (i, o) in out.iter_mut().enumerate() {
        let top = f64::from(a[i]) * (1.0 - tx) + f64::from(b[i]) * tx;
        let bottom = f64::from(c[i]) * (1.0 - tx) + f64::from(d[i]) * tx;
        *o = (top * (1.0 - ty) + bottom * ty).round() as u8;
    }
    out
}

/// The sheet `quad` of the picture as a straight page; `None` for corners that span no area.
pub fn warp(frame: &Frame, quad: &Quad) -> Option<Frame> {
    let (w, h) = size(quad)?;
    let m = mapping(quad, w - 1.0, h - 1.0)?;
    let (pw, ph) = (w as u32, h as u32);
    let mut rgb = Vec::with_capacity(pw as usize * ph as usize * 3);
    for y in 0..ph {
        for x in 0..pw {
            let (x, y) = (f64::from(x), f64::from(y));
            let z = m[6] * x + m[7] * y + 1.0;
            let u = (m[0] * x + m[1] * y + m[2]) / z;
            let v = (m[3] * x + m[4] * y + m[5]) / z;
            rgb.extend_from_slice(&sample(frame, u, v));
        }
    }
    Frame::new(pw, ph, rgb)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_sheet_becomes_a_full_bright_page() {
        let corners = [(120.0, 60.0), (520.0, 90.0), (500.0, 400.0), (90.0, 380.0)];
        let table = crate::scan::detect::tests::table(640, 480, corners);
        // a little inside the sheet, so that no table shows at the edge
        let inner = [(126.0, 66.0), (514.0, 96.0), (494.0, 394.0), (96.0, 374.0)];
        let page = warp(&table, &Quad(inner)).unwrap();
        assert!(page.w > 350 && page.h > 250, "{}x{}", page.w, page.h);
        assert!(page.rgb.iter().all(|v| *v > 200), "only paper on the page");
    }

    #[test]
    fn a_place_on_the_page_is_found_on_the_picture_and_back() {
        let corners = [(120.0, 60.0), (520.0, 90.0), (500.0, 400.0), (90.0, 380.0)];
        let quad = Quad(corners);
        let plane = Plane::of(&quad).unwrap();
        let (w, h) = size(&quad).unwrap();
        let page = [
            (0.0, 0.0),
            (w - 1.0, 0.0),
            (w - 1.0, h - 1.0),
            (0.0, h - 1.0),
        ];
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1) < 0.05;
        for (p, corner) in page.into_iter().zip(corners) {
            assert!(near(plane.on(p), corner), "{p:?}: {:?}", plane.on(p));
            assert!(near(plane.under(corner), p), "{corner:?}");
        }
        let inside = (w * 0.3, h * 0.7);
        assert!(near(plane.under(plane.on(inside)), inside));
        assert!(near(Plane::WHOLE.on(inside), inside));
        assert!(Plane::of(&Quad([(3.0, 3.0); 4])).is_none());
    }

    #[test]
    fn the_whole_picture_stays_as_it_is_and_no_area_is_no_page() {
        let mut rgb = Vec::new();
        for i in 0..(8 * 6) {
            rgb.extend_from_slice(&[(i * 5) as u8, 0, 255 - (i * 5) as u8]);
        }
        let frame = Frame::new(8, 6, rgb).unwrap();
        assert_eq!(warp(&frame, &Quad::whole(8, 6)).unwrap(), frame);
        let point = Quad([(3.0, 3.0); 4]);
        assert!(warp(&frame, &point).is_none());
    }
}
