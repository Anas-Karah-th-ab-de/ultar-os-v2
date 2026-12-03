//! How a picture sits in the window: fitted or at a zoom factor, moved, turned by quarter
//! turns – and its pixels for the window's picture area. No input/output.

use crate::decode::Picture;

/// The zoom steps of "larger" and "smaller".
pub const STEPS: [f32; 12] = [
    0.05, 0.1, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0,
];

/// How large the picture is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zoom {
    /// As large as the area allows, never larger than its own pixels.
    Fit,
    /// Window pixels per picture pixel.
    Factor(f32),
}

/// The view of one picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// The zoom.
    pub zoom: Zoom,
    /// Quarter turns clockwise (0–3).
    pub turn: u8,
    /// The point of the turned picture at the middle of the area (picture pixels); used
    /// while the picture is larger than the area.
    pub centre: (f32, f32),
}

impl Default for View {
    fn default() -> View {
        View {
            zoom: Zoom::Fit,
            turn: 0,
            centre: (0.0, 0.0),
        }
    }
}

impl View {
    /// A fitted, unturned view of a picture of `size`.
    pub fn of(size: (u32, u32)) -> View {
        View {
            centre: (size.0 as f32 / 2.0, size.1 as f32 / 2.0),
            ..View::default()
        }
    }

    /// The picture's size as turned.
    pub fn turned(&self, size: (u32, u32)) -> (u32, u32) {
        if self.turn % 2 == 1 {
            (size.1, size.0)
        } else {
            size
        }
    }

    /// Window pixels per picture pixel.
    pub fn scale(&self, size: (u32, u32), area: (u32, u32)) -> f32 {
        let (w, h) = self.turned(size);
        match self.zoom {
            Zoom::Factor(f) => f,
            Zoom::Fit => (area.0.max(1) as f32 / w.max(1) as f32)
                .min(area.1.max(1) as f32 / h.max(1) as f32)
                .min(1.0),
        }
    }

    /// The next larger step.
    pub fn zoom_in(&mut self, size: (u32, u32), area: (u32, u32)) {
        let now = self.scale(size, area);
        let next = STEPS.iter().copied().find(|s| *s > now * 1.01);
        self.zoom = Zoom::Factor(next.unwrap_or(STEPS[STEPS.len() - 1]));
    }

    /// The next smaller step.
    pub fn zoom_out(&mut self, size: (u32, u32), area: (u32, u32)) {
        let now = self.scale(size, area);
        let next = STEPS.iter().rev().copied().find(|s| *s < now * 0.99);
        self.zoom = Zoom::Factor(next.unwrap_or(STEPS[0]));
    }

    /// A quarter turn clockwise; the middle of the area stays on the same point.
    pub fn turn(&mut self, size: (u32, u32)) {
        let (x, y) = self.centre;
        self.turn = (self.turn + 1) % 4;
        // the point (x, y) lands at (old height - y, x); the old height is the new width
        let (width, _) = self.turned(size);
        self.centre = (width as f32 - y, x);
    }

    /// Moves the picture by window pixels (a drag), within what there is to see.
    pub fn move_by(&mut self, dx: f32, dy: f32, size: (u32, u32), area: (u32, u32)) {
        let s = self.scale(size, area);
        self.centre = (self.centre.0 - dx / s, self.centre.1 - dy / s);
        self.settle(size, area);
    }

    /// Keeps the middle where the area stays filled (after a move, a zoom or a new size).
    pub fn settle(&mut self, size: (u32, u32), area: (u32, u32)) {
        let s = self.scale(size, area);
        let (w, h) = self.turned(size);
        let axis = |c: f32, pic: u32, win: u32| {
            let half = win as f32 / (2.0 * s);
            if pic as f32 <= 2.0 * half {
                pic as f32 / 2.0
            } else {
                c.clamp(half, pic as f32 - half)
            }
        };
        self.centre = (
            axis(self.centre.0, w, area.0),
            axis(self.centre.1, h, area.1),
        );
    }

    /// The point of the turned picture at the area's top left corner (negative where the
    /// picture is smaller than the area and sits in its middle).
    fn origin(&self, size: (u32, u32), area: (u32, u32)) -> (f32, f32) {
        let s = self.scale(size, area);
        let mut settled = *self;
        settled.settle(size, area);
        (
            settled.centre.0 - area.0 as f32 / (2.0 * s),
            settled.centre.1 - area.1 as f32 / (2.0 * s),
        )
    }
}

/// The pixel of the unturned picture a point of the turned picture shows.
fn source(turn: u8, size: (u32, u32), u: u32, v: u32) -> (u32, u32) {
    let (w, h) = size;
    match turn % 4 {
        0 => (u, v),
        1 => (v, h - 1 - u),
        2 => (w - 1 - u, h - 1 - v),
        _ => (w - 1 - v, u),
    }
}

/// The picture as the area shows it: `area` pixels (blue, green, red, opaque), the rest and
/// what shines through filled with `ground`. Shown smaller, each pixel is the mean of up to
/// 3 × 3 picture pixels; shown larger, picture pixels stay sharp.
pub fn render(pic: &Picture, area: (u32, u32), view: &View, ground: [u8; 3]) -> Vec<u8> {
    let (aw, ah) = (area.0.max(1), area.1.max(1));
    let size = (pic.width, pic.height);
    let (tw, th) = view.turned(size);
    let s = view.scale(size, (aw, ah));
    let (ox, oy) = view.origin(size, (aw, ah));
    let taps = if s >= 1.0 {
        1
    } else {
        ((1.0 / s).ceil() as u32).clamp(1, 3)
    };
    let mut out = Vec::with_capacity(aw as usize * ah as usize * 4);
    for dy in 0..ah {
        for dx in 0..aw {
            let (mut sum, mut alpha) = ([0u32; 3], 0u32);
            for j in 0..taps {
                for i in 0..taps {
                    let u = ox + (dx as f32 + (i as f32 + 0.5) / taps as f32) / s;
                    let v = oy + (dy as f32 + (j as f32 + 0.5) / taps as f32) / s;
                    if u < 0.0 || v < 0.0 || u >= tw as f32 || v >= th as f32 {
                        continue;
                    }
                    let (x, y) = source(view.turn, size, u as u32, v as u32);
                    let at = (y as usize * pic.width as usize + x as usize) * 4;
                    let a = u32::from(pic.rgba[at + 3]);
                    for (c, total) in sum.iter_mut().enumerate() {
                        *total += u32::from(pic.rgba[at + c]) * a;
                    }
                    alpha += a;
                }
            }
            // what the taps did not cover, and what is transparent, shows the ground
            let all = taps * taps * 255;
            let mix = |c: usize| ((sum[c] + u32::from(ground[c]) * (all - alpha)) / all) as u8;
            out.extend_from_slice(&[mix(2), mix(1), mix(0), 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 × 2 picture: left half red, right half blue; the top left pixel green.
    fn picture() -> Picture {
        let mut rgba = Vec::new();
        for y in 0..2 {
            for x in 0..4 {
                let px = match (x, y) {
                    (0, 0) => [0, 255, 0, 255],
                    (0 | 1, _) => [255, 0, 0, 255],
                    _ => [0, 0, 255, 255],
                };
                rgba.extend_from_slice(&px);
            }
        }
        Picture::new(4, 2, rgba).unwrap()
    }

    fn at(data: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * width + x) * 4) as usize;
        [data[i + 2], data[i + 1], data[i]]
    }

    #[test]
    fn a_small_picture_sits_in_the_middle_at_its_own_size() {
        let pic = picture();
        let view = View::of((4, 2));
        assert_eq!(view.scale((4, 2), (8, 6)), 1.0);
        let out = render(&pic, (8, 6), &view, [9, 9, 9]);
        assert_eq!(out.len(), 8 * 6 * 4);
        assert_eq!(at(&out, 8, 0, 0), [9, 9, 9]);
        assert_eq!(at(&out, 8, 2, 2), [0, 255, 0]);
        assert_eq!(at(&out, 8, 3, 3), [255, 0, 0]);
        assert_eq!(at(&out, 8, 5, 2), [0, 0, 255]);
        assert_eq!(at(&out, 8, 6, 2), [9, 9, 9]);
    }

    #[test]
    fn zoom_steps_and_fit() {
        let size = (4000, 2000);
        let area = (1000, 800);
        let mut view = View::of(size);
        assert_eq!(view.scale(size, area), 0.25);
        view.zoom_in(size, area);
        assert_eq!(view.zoom, Zoom::Factor(0.5));
        view.zoom_out(size, area);
        view.zoom_out(size, area);
        assert_eq!(view.zoom, Zoom::Factor(0.1));
        for _ in 0..20 {
            view.zoom_in(size, area);
        }
        assert_eq!(view.zoom, Zoom::Factor(8.0));
        for _ in 0..20 {
            view.zoom_out(size, area);
        }
        assert_eq!(view.zoom, Zoom::Factor(0.05));
    }

    #[test]
    fn a_large_view_moves_only_within_the_picture() {
        let size = (400, 200);
        let area = (100, 100);
        let mut view = View::of(size);
        view.zoom = Zoom::Factor(1.0);
        view.move_by(10_000.0, 10_000.0, size, area);
        assert_eq!(view.centre, (50.0, 50.0));
        view.move_by(-10_000.0, -10_000.0, size, area);
        assert_eq!(view.centre, (350.0, 150.0));
        // smaller than the area: it stays in the middle
        view.zoom = Zoom::Factor(0.1);
        view.move_by(30.0, 30.0, size, area);
        assert_eq!(view.centre, (200.0, 100.0));
    }

    #[test]
    fn a_quarter_turn_stands_the_picture_up() {
        let pic = picture();
        let mut view = View::of((4, 2));
        view.turn((4, 2));
        assert_eq!(view.turned((4, 2)), (2, 4));
        assert_eq!(view.centre, (1.0, 2.0));
        let out = render(&pic, (2, 4), &view, [0, 0, 0]);
        // clockwise: the top left pixel (green) is now top right, red on top, blue below
        assert_eq!(at(&out, 2, 1, 0), [0, 255, 0]);
        assert_eq!(at(&out, 2, 0, 0), [255, 0, 0]);
        assert_eq!(at(&out, 2, 0, 3), [0, 0, 255]);
        for _ in 0..3 {
            view.turn((4, 2));
        }
        assert_eq!((view.turn, view.centre), (0, (2.0, 1.0)));
        assert_eq!(render(&pic, (4, 2), &view, [0, 0, 0]), {
            let v = View::of((4, 2));
            render(&pic, (4, 2), &v, [0, 0, 0])
        });
    }

    #[test]
    fn shown_smaller_pixels_are_mixed_and_transparency_shows_the_ground() {
        let pic = picture();
        let mut view = View::of((4, 2));
        view.zoom = Zoom::Factor(0.5);
        let out = render(&pic, (2, 1), &view, [0, 0, 0]);
        // left: green + three red; right: blue
        assert_eq!(at(&out, 2, 0, 0), [191, 63, 0]);
        assert_eq!(at(&out, 2, 1, 0), [0, 0, 255]);
        let clear = Picture::new(1, 1, vec![255, 255, 255, 0]).unwrap();
        let out = render(&clear, (1, 1), &View::of((1, 1)), [10, 20, 30]);
        assert_eq!(at(&out, 1, 0, 0), [10, 20, 30]);
    }
}
