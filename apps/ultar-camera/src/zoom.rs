//! Zoom: the middle of the camera's picture, enlarged. It is a part of the picture and shows no
//! more than the camera saw; a camera with a lens that moves is not driven yet.

use crate::frame::Frame;

/// Quality of a picture that is encoded again because only its middle is kept.
const QUALITY: u8 = 92;

/// How much of the picture is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Zoom {
    /// All of it.
    #[default]
    One,
    /// The middle, twice as large.
    Two,
    /// The middle, four times as large.
    Four,
}

impl Zoom {
    /// The steps in the order they are offered.
    pub const ALL: [Zoom; 3] = [Zoom::One, Zoom::Two, Zoom::Four];

    /// How many times larger.
    pub const fn times(self) -> u32 {
        match self {
            Zoom::One => 1,
            Zoom::Two => 2,
            Zoom::Four => 4,
        }
    }

    /// The next step closer (`true`) or back; the same one at either end.
    pub fn step(self, closer: bool) -> Zoom {
        let at = Self::ALL.iter().position(|z| *z == self).unwrap_or(0);
        let to = if closer { at + 1 } else { at.saturating_sub(1) };
        Self::ALL.get(to).copied().unwrap_or(self)
    }

    /// The part of `frame` that is shown.
    pub fn of(self, frame: Frame) -> Frame {
        let by = self.times();
        if by == 1 {
            return frame;
        }
        // even sizes: a film keeps its colour in pairs of pixels
        let (w, h) = ((frame.w / by) & !1, (frame.h / by) & !1);
        if w < 2 || h < 2 {
            return frame;
        }
        let (x, y) = ((frame.w - w) / 2, (frame.h - h) / 2);
        let (from, len) = ((x * 3) as usize, (w * 3) as usize);
        let rows = frame.rgb.chunks_exact(frame.w as usize * 3);
        let rows = rows.skip(y as usize).take(h as usize);
        let rgb = rows.flat_map(|row| &row[from..from + len]).copied();
        let rgb = rgb.collect();
        Frame { w, h, rgb }
    }

    /// The camera's picture `jpeg` as it is kept: itself, or – `frame` being the part of it that
    /// is shown – that part encoded again.
    pub fn kept(self, jpeg: &[u8], frame: &Frame) -> Option<Vec<u8>> {
        match self {
            Zoom::One => Some(jpeg.to_vec()),
            Zoom::Two | Zoom::Four => frame.to_jpeg(QUALITY, false),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Every pixel says where it is.
    fn grid(w: u32, h: u32) -> Frame {
        let at = |i: u32| [(i % w) as u8, (i / w) as u8, 0];
        Frame::new(w, h, (0..w * h).flat_map(at).collect()).unwrap()
    }

    #[test]
    fn the_middle_is_kept() {
        let two = Zoom::Two.of(grid(16, 8));
        assert_eq!((two.w, two.h), (8, 4));
        assert_eq!(two.at(0, 0), [4, 2, 0]);
        assert_eq!(two.at(7, 3), [11, 5, 0]);
        let four = Zoom::Four.of(grid(16, 8));
        assert_eq!((four.w, four.h), (4, 2));
        assert_eq!(four.at(0, 0), [6, 3, 0]);
        assert_eq!(Zoom::One.of(grid(16, 8)), grid(16, 8));
        // a picture with nothing left in the middle stays whole
        assert_eq!(Zoom::Four.of(grid(6, 6)), grid(6, 6));
        // odd sizes
        let odd = Zoom::Two.of(grid(15, 9));
        assert_eq!((odd.w, odd.h), (6, 4));
        assert_eq!(odd.rgb.len(), 6 * 4 * 3);
    }

    #[test]
    fn the_steps_end_at_both_ends() {
        assert_eq!(Zoom::One.step(false), Zoom::One);
        assert_eq!(Zoom::One.step(true), Zoom::Two);
        assert_eq!(Zoom::Two.step(true), Zoom::Four);
        assert_eq!(Zoom::Four.step(true), Zoom::Four);
        assert_eq!(Zoom::Four.step(false), Zoom::Two);
    }

    #[test]
    fn the_whole_picture_is_never_encoded_again() {
        let whole = grid(16, 8);
        let kept = Zoom::One.kept(b"the camera's own", &whole).unwrap();
        assert_eq!(kept, b"the camera's own");
        let part = Zoom::Two.of(whole);
        let kept = Zoom::Two.kept(b"the camera's own", &part).unwrap();
        let back = Frame::from_jpeg(&kept).unwrap();
        assert_eq!((back.w, back.h), (8, 4));
    }
}
