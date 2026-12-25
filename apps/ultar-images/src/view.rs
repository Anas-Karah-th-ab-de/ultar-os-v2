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

    /// The zoom `factor` with the shown point `point` ([`View::under`]) at window pixel `at` of
    /// the area: a pinch keeps what was between the fingers between them, also when both
    /// move on.
    pub fn zoom_at(
        &mut self,
        factor: f32,
        point: (f32, f32),
        at: (f32, f32),
        size: (u32, u32),
        area: (u32, u32),
    ) {
        if !factor.is_finite() {
            return;
        }
        let f = factor.clamp(STEPS[0], STEPS[STEPS.len() - 1]);
        self.zoom = Zoom::Factor(f);
        self.centre = (
            point.0 - (at.0 - area.0 as f32 / 2.0) / f,
            point.1 - (at.1 - area.1 as f32 / 2.0) / f,
        );
        self.settle(size, area);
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

impl View {
    /// Where a point of the (unturned) picture lies in the area, in window pixels.
    pub fn place(&self, size: (u32, u32), area: (u32, u32), point: (f32, f32)) -> (f32, f32) {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let (x, y) = point;
        let (u, v) = match self.turn % 4 {
            0 => (x, y),
            1 => (h - y, x),
            2 => (w - x, h - y),
            _ => (y, w - x),
        };
        self.over(size, area, (u, v))
    }

    /// Where a point of the picture as it is shown (turned) lies in the area, in window pixels.
    pub fn over(&self, size: (u32, u32), area: (u32, u32), point: (f32, f32)) -> (f32, f32) {
        let s = self.scale(size, area);
        let (ox, oy) = self.origin(size, area);
        ((point.0 - ox) * s, (point.1 - oy) * s)
    }

    /// The point of the picture as it is shown (turned) at window pixel `at` of the area.
    pub fn under(&self, size: (u32, u32), area: (u32, u32), at: (f32, f32)) -> (f32, f32) {
        let s = self.scale(size, area);
        let (ox, oy) = self.origin(size, area);
        (ox + at.0 / s, oy + at.1 / s)
    }

    /// The point of the (unturned) picture under a window pixel of the area (it may lie
    /// outside the picture).
    pub fn point_at(&self, size: (u32, u32), area: (u32, u32), at: (f32, f32)) -> (f32, f32) {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let (u, v) = self.under(size, area, at);
        match self.turn % 4 {
            0 => (u, v),
            1 => (v, h - u),
            2 => (w - u, h - v),
            _ => (w - v, u),
        }
    }
}

/// Draws the outline of a box (`x0`, `y0`)–(`x1`, `y1`) in window pixels, `thick` wide, into
/// rendered pixels of an area (blue, green, red, opaque); what lies outside is left out.
pub fn outline(
    data: &mut [u8],
    area: (u32, u32),
    from: (f32, f32),
    to: (f32, f32),
    colour: [u8; 3],
) {
    const THICK: i64 = 2;
    let (aw, ah) = (i64::from(area.0), i64::from(area.1));
    let (x0, x1) = (
        from.0.min(to.0).round() as i64,
        from.0.max(to.0).round() as i64,
    );
    let (y0, y1) = (
        from.1.min(to.1).round() as i64,
        from.1.max(to.1).round() as i64,
    );
    let mut put = |x: i64, y: i64| {
        if x >= 0 && y >= 0 && x < aw && y < ah {
            let at = ((y * aw + x) * 4) as usize;
            data[at..at + 3].copy_from_slice(&[colour[2], colour[1], colour[0]]);
        }
    };
    for t in 0..THICK {
        for x in x0.max(-THICK)..=x1.min(aw + THICK) {
            put(x, y0 + t);
            put(x, y1 - t);
        }
        for y in y0.max(-THICK)..=y1.min(ah + THICK) {
            put(x0 + t, y);
            put(x1 - t, y);
        }
    }
}

/// Draws a line around four corners in window pixels, as [`outline`] does around an upright box.
pub fn around(data: &mut [u8], area: (u32, u32), corners: [(f32, f32); 4], colour: [u8; 3]) {
    let [a, b, c, d] = corners;
    let same = |p: f32, q: f32| (p - q).abs() < 0.5;
    if same(a.1, b.1) && same(b.0, c.0) || same(a.0, b.0) && same(b.1, c.1) {
        return outline(data, area, a, c, colour);
    }
    for (from, to) in [(a, b), (b, c), (c, d), (d, a)] {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let steps = dx.abs().max(dy.abs()).ceil().clamp(1.0, 20_000.0) as u32;
        for i in 0..=steps {
            let part = i as f32 / steps as f32;
            let (x, y) = (from.0 + dx * part, from.1 + dy * part);
            // (two pixels thick, as the upright ones)
            outline(data, area, (x, y), (x + 1.0, y + 1.0), colour);
        }
    }
}

/// Darkens what lies between four corners in window pixels; `part` of 255: how much.
pub fn shade(data: &mut [u8], area: (u32, u32), corners: [(f32, f32); 4], part: u32) {
    let range = |v: fn(&(f32, f32)) -> f32, long: u32| {
        let all = corners.map(|p| v(&p));
        let low = all
            .iter()
            .copied()
            .fold(f32::MAX, f32::min)
            .floor()
            .max(0.0) as u32;
        let high = all.iter().copied().fold(0.0, f32::max).ceil() as u32;
        low..high.min(long)
    };
    for y in range(|p| p.1, area.1) {
        for x in range(|p| p.0, area.0) {
            if crate::change::within(&corners, (x as f32 + 0.5, y as f32 + 0.5)) {
                let at = (y as usize * area.0 as usize + x as usize) * 4;
                for c in &mut data[at..at + 3] {
                    *c = (u32::from(*c) * (255 - part) / 255) as u8;
                }
            }
        }
    }
}

/// The pixel of the unturned picture a point of the turned picture shows.
pub(crate) fn source(turn: u8, size: (u32, u32), u: u32, v: u32) -> (u32, u32) {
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
                    let px = pic.pixel(x, y).map(u32::from);
                    let a = px[3];
                    for (total, c) in sum.iter_mut().zip(px) {
                        *total += c * a;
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
    fn points_map_to_the_window_and_back_in_every_turn() {
        let size = (400, 200);
        let area = (300, 300);
        for (turn, zoom) in [
            (0, Zoom::Fit),
            (1, Zoom::Factor(2.0)),
            (2, Zoom::Factor(0.5)),
            (3, Zoom::Fit),
        ] {
            let mut view = View::of(size);
            for _ in 0..turn {
                view.turn(size);
            }
            view.zoom = zoom;
            view.settle(size, area);
            for point in [(0.0, 0.0), (400.0, 200.0), (123.0, 77.0)] {
                let at = view.place(size, area, point);
                let back = view.point_at(size, area, at);
                assert!(
                    (back.0 - point.0).abs() < 0.01 && (back.1 - point.1).abs() < 0.01,
                    "turn {turn} {zoom:?}: {point:?} -> {at:?} -> {back:?}"
                );
            }
        }
        // fitted and upright: the picture's corner sits where the fitted picture starts
        let view = View::of(size);
        assert_eq!(view.place(size, area, (0.0, 0.0)), (0.0, 75.0));
        assert_eq!(view.place(size, area, (400.0, 200.0)), (300.0, 225.0));
    }

    #[test]
    fn outlines_are_drawn_inside_the_area_only() {
        let mut data = vec![0u8; 10 * 10 * 4];
        outline(&mut data, (10, 10), (2.0, 2.0), (7.0, 7.0), [255, 0, 0]);
        assert_eq!(at(&data, 10, 2, 2), [255, 0, 0]);
        assert_eq!(at(&data, 10, 7, 5), [255, 0, 0]);
        assert_eq!(at(&data, 10, 5, 5), [0, 0, 0]);
        // partly and wholly outside: no panic, nothing written beyond the buffer
        outline(
            &mut data,
            (10, 10),
            (-50.0, -50.0),
            (5.0, 500.0),
            [0, 255, 0],
        );
        outline(
            &mut data,
            (10, 10),
            (100.0, 100.0),
            (200.0, 200.0),
            [0, 255, 0],
        );
        assert_eq!(at(&data, 10, 5, 9), [0, 255, 0]);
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
