//! The ring of the security frame around a system dialog (UI plan §3.3): `t` device pixels
//! of the protected colour just outside the window's frame, following the window's corners –
//! a rounded window gets a rounded ring (no square corners around round ones), a window
//! without rounded corners (maximised, snapped) a square one.

use crate::geom::Rect;
use crate::pixels::{self, Image};

/// One corner of the ring: `(r + t)²` pixels, the arc's centre at the window's inner corner.
/// `flip_x` / `flip_y` mirror the top-left corner into the others.
fn corner(r: i32, t: i32, color: u32, flip_x: bool, flip_y: bool) -> Option<Image> {
    let n = (r + t).max(1) as u32;
    let mut img = Image::new(n, n, 0)?;
    // the arc's centre, measured from the piece's outer corner
    let c = (r + t) as f32;
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = ((c - px).powi(2) + (c - py).powi(2)).sqrt();
            let outer = ((r + t) as f32 - d + 0.5).clamp(0.0, 1.0);
            let inner = if r == 0 {
                // a square window: the ring fills its square corner
                0.0
            } else {
                (r as f32 - d + 0.5).clamp(0.0, 1.0)
            };
            let cover = if r == 0 { 1.0 } else { outer - inner };
            let (ix, iy) = (
                if flip_x { n - 1 - x } else { x },
                if flip_y { n - 1 - y } else { y },
            );
            img.data_mut()[(iy * n + ix) as usize] = scaled(color, (cover * 255.0).round() as u32);
        }
    }
    Some(img)
}

fn scaled(color: u32, amount: u32) -> u32 {
    let a = amount.min(255);
    let ch = |shift: u32| (((color >> shift) & 0xff) * a / 255) << shift;
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Paints the ring around the window frame `f` (device pixels): `t` thick, its inner edge
/// rounded with the window's corner radius `r` (0: square).
pub fn paint(frame: &mut Image, clip: &Rect, f: Rect, t: i32, r: i32, color: u32) {
    let r = r.clamp(0, (f.w / 2).min(f.h / 2).max(0));
    for (flip_x, flip_y) in [(false, false), (true, false), (false, true), (true, true)] {
        let x = if flip_x { f.max_x() - r } else { f.x - t };
        let y = if flip_y { f.max_y() - r } else { f.y - t };
        if let Some(piece) = corner(r, t, color, flip_x, flip_y) {
            pixels::blend(frame, x, y, &piece, piece.bounds(), clip);
        }
    }
    for edge in [
        Rect::new(f.x + r, f.y - t, f.w - 2 * r, t),
        Rect::new(f.x + r, f.max_y(), f.w - 2 * r, t),
        Rect::new(f.x - t, f.y + r, t, f.h - 2 * r),
        Rect::new(f.max_x(), f.y + r, t, f.h - 2 * r),
    ] {
        if !edge.is_empty() {
            pixels::fill(frame, edge, clip, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: u32 = 0xff_2e_a0_43;

    fn ring(r: i32) -> Image {
        let mut img = Image::new(60, 60, 0).unwrap();
        let clip = img.bounds();
        paint(&mut img, &clip, Rect::new(10, 10, 40, 40), 2, r, GREEN);
        img
    }

    #[test]
    fn a_rounded_window_gets_a_rounded_ring() {
        let img = ring(8);
        // the square corner outside the arc stays empty
        assert_eq!(
            img.pixel(8, 8),
            Some(0),
            "no square corner around a round one"
        );
        // the straight edges are the colour
        assert_eq!(img.pixel(30, 8), Some(GREEN));
        assert_eq!(img.pixel(8, 30), Some(GREEN));
        assert_eq!(img.pixel(30, 50), Some(GREEN));
        // on the arc, 45° from the centre (18, 18) at radius 9: covered
        let on_arc = img.pixel(11, 11).unwrap();
        assert!(on_arc >> 24 > 0x80, "{on_arc:08x}");
        // inside the window nothing is drawn
        assert_eq!(img.pixel(13, 13), Some(0));
        assert_eq!(img.pixel(30, 30), Some(0));
    }

    #[test]
    fn a_square_window_gets_a_square_ring() {
        let img = ring(0);
        assert_eq!(img.pixel(8, 8), Some(GREEN));
        assert_eq!(img.pixel(51, 51), Some(GREEN));
        assert_eq!(img.pixel(10, 10), Some(0));
    }
}
