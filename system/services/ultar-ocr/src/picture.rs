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

impl Picture {
    /// A picture from its pixels; `None` when size and data do not fit.
    pub fn new(w: usize, h: usize, rgb: Vec<u8>) -> Option<Picture> {
        (w > 0 && h > 0 && rgb.len() == w * h * 3).then_some(Picture { w, h, rgb })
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
}
