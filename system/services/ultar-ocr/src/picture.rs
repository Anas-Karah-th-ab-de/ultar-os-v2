//! A picture as the recognition takes it (red, green, blue per pixel) and a place in it.

/// A picture: `w` x `h` pixels, three bytes each, row after row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Picture {
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
    /// The pixels.
    pub rgb: Vec<u8>,
}

/// A rectangle in a picture, in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// A strip of a picture along a line of text: a rectangle that lies as the line does. Level text
/// gives an upright strip; on a photo taken at an angle the strip is slanted, on a page that lies
/// on its side it stands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Strip {
    /// Its middle, in pixels: from the left.
    pub x: f32,
    /// Its middle, in pixels: from the top.
    pub y: f32,
    /// Length along the line.
    pub w: f32,
    /// Height across it.
    pub h: f32,
    /// Which way the line runs from its left end as it is read: radians, clockwise from level.
    pub turn: f32,
}

impl Strip {
    /// The upright strip that is `r`.
    pub fn upright(r: Rect) -> Strip {
        Strip {
            x: r.x + r.w / 2.0,
            y: r.y + r.h / 2.0,
            w: r.w,
            h: r.h,
            turn: 0.0,
        }
    }

    /// The place in the picture `along` the line and `across` it, from the strip's upper left
    /// corner as the line is read.
    pub fn at(&self, along: f32, across: f32) -> (f32, f32) {
        let (sin, cos) = self.turn.sin_cos();
        let (a, b) = (along - self.w / 2.0, across - self.h / 2.0);
        (self.x + a * cos - b * sin, self.y + a * sin + b * cos)
    }

    /// The same strip read from its other end: a page that lies upside down.
    pub fn flipped(mut self) -> Strip {
        self.turn += std::f32::consts::PI;
        self
    }

    /// The part of the strip between `from` and `to` of its length (0..=1).
    pub fn part(&self, from: f32, to: f32) -> Strip {
        let (x, y) = self.at((from + to) / 2.0 * self.w, self.h / 2.0);
        Strip {
            x,
            y,
            w: ((to - from) * self.w).max(1.0),
            ..*self
        }
    }

    /// The strip between `top` and `ground` of its height (from its upper edge, in pixels).
    pub fn rows(&self, top: f32, ground: f32) -> Strip {
        let (x, y) = self.at(self.w / 2.0, (top + ground) / 2.0);
        Strip {
            x,
            y,
            h: (ground - top).max(1.0),
            ..*self
        }
    }

    /// The upright rectangle around it, as far as it lies in a picture of `w` x `h` pixels.
    pub fn bounds(&self, w: f32, h: f32) -> Rect {
        let (sin, cos) = (self.turn.sin().abs(), self.turn.cos().abs());
        let half = (
            (self.w * cos + self.h * sin) / 2.0,
            (self.w * sin + self.h * cos) / 2.0,
        );
        let (x0, y0) = ((self.x - half.0).max(0.0), (self.y - half.1).max(0.0));
        Rect {
            x: x0,
            y: y0,
            w: ((self.x + half.0).min(w) - x0).max(0.0),
            h: ((self.y + half.1).min(h) - y0).max(0.0),
        }
    }
}

impl Picture {
    /// A picture from its pixels; `None` when size and data do not fit.
    pub fn new(w: usize, h: usize, rgb: Vec<u8>) -> Option<Picture> {
        (w > 0 && h > 0 && rgb.len() == w * h * 3).then_some(Picture { w, h, rgb })
    }

    /// How light it is at the place `at` ([`Strip::at`]), 0 to 255.
    pub fn light(&self, at: (f32, f32)) -> f32 {
        let [r, g, b] = self.sample(at.0 - 0.5, at.1 - 0.5);
        0.3 * r + 0.6 * g + 0.1 * b
    }

    /// The colour at a place between pixels (the four around it, weighted); places outside
    /// take the nearest edge.
    pub fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (
            x.clamp(0.0, (self.w - 1) as f32),
            y.clamp(0.0, (self.h - 1) as f32),
        );
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let at = |px: usize, py: usize, c: usize| f32::from(self.rgb[(py * self.w + px) * 3 + c]);
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
            let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
            *o = top * (1.0 - ty) + bottom * ty;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_between_pixels_is_their_mix() {
        let p = Picture::new(2, 1, vec![0, 0, 0, 100, 200, 50]).unwrap_or_else(|| unreachable!());
        assert_eq!(p.sample(0.5, 0.0), [50.0, 100.0, 25.0]);
        assert_eq!(p.sample(-3.0, 9.0), [0.0, 0.0, 0.0]);
        assert!(Picture::new(2, 2, vec![0; 5]).is_none());
    }

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn a_strip_knows_its_corners_however_it_lies() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            w: 100.0,
            h: 30.0,
        };
        let level = Strip::upright(rect);
        assert!(near(level.at(0.0, 0.0), (10.0, 20.0)));
        assert!(near(level.at(100.0, 30.0), (110.0, 50.0)));
        assert_eq!(level.bounds(500.0, 500.0), rect);
        assert_eq!(level.bounds(60.0, 500.0).w, 50.0, "not beyond the picture");
        // read from the other end: its start is the far corner
        assert!(near(level.flipped().at(0.0, 0.0), (110.0, 50.0)));
        // on its side, running down: the upper edge of the line is on the right
        let side = Strip {
            turn: std::f32::consts::FRAC_PI_2,
            ..level
        };
        assert!(near(side.at(0.0, 0.0), (75.0, -15.0)));
        assert!(near(side.at(100.0, 30.0), (45.0, 85.0)));
        let half = level.part(0.5, 1.0);
        assert!(near(half.at(0.0, 0.0), (60.0, 20.0)) && half.w == 50.0);
    }
}
