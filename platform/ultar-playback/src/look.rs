//! How a decoded picture becomes one to be shown: its colours, the shape of its points
//! ([`crate::shape`]) and the way it stands (a phone held upright records its films lying down
//! and writes into the file how they are to be turned).

use crate::shape::{self, Said};
use crate::video::MAX_WIDTH;
use crate::Picture;
use openh264::formats::YUVSource;

/// What is known about a film before its first picture.
#[derive(Debug, Default)]
pub(crate) struct Look {
    /// The stream's own words.
    pub said: Said,
    /// The file's.
    pub turn: Turn,
}

impl Look {
    /// The file says that a film of `size` points is to be shown with the sides `shown`, in
    /// whatever measure (0: not said).
    pub(crate) fn shown_as(&mut self, size: (u32, u32), shown: (u32, u32)) {
        let point = (shown.0.checked_mul(size.1), shown.1.checked_mul(size.0));
        if let (Some(across @ 1..), Some(down @ 1..)) = point {
            self.said.point = (across, down);
        }
    }

    /// A decoded picture as `0xXXRRGGBB` rows; one wider than [`MAX_WIDTH`] keeps every second
    /// (third …) point.
    pub(crate) fn picture(&self, yuv: &impl YUVSource) -> Picture {
        let (w, h) = yuv.dimensions();
        let step = w.div_ceil(MAX_WIDTH).max(1);
        let (ow, oh) = (w / step, h / step);
        let half = ow.div_ceil(2);
        let colours = Colours::of(&self.said, (w, h));
        let strides = yuv.strides();
        let mut xrgb = vec![0; ow * oh * 4];
        let mut kept: [Vec<u8>; 3] = Default::default();
        let [keep_y, keep_u, keep_v] = &mut kept;
        for (row, out) in xrgb.chunks_exact_mut((ow * 4).max(1)).enumerate() {
            let row = row * step;
            let y = thinned(&yuv.y()[row * strides.0..], ow, step, keep_y);
            let u = thinned(&yuv.u()[row / 2 * strides.1..], half, step, keep_u);
            let v = thinned(&yuv.v()[row / 2 * strides.2..], half, step, keep_v);
            colours.row((y, u, v), out);
        }
        self.turn.turned(Picture {
            width: ow as u32,
            height: oh as u32,
            shape: shape::shown((w as u32, h as u32), self.said.point),
            xrgb,
        })
    }
}

/// `count` numbers of a row, every `step`th one (`kept` is where they stand then).
fn thinned<'a>(row: &'a [u8], count: usize, step: usize, kept: &'a mut Vec<u8>) -> &'a [u8] {
    if step == 1 {
        return &row[..count];
    }
    kept.clear();
    kept.extend(row.iter().step_by(step).take(count));
    kept
}

/// What brightness (`y`) and the two colour numbers (`u`, `v`) add to red, green and blue, 16
/// bits behind the point.
struct Colours {
    black: i32,
    y: i32,
    v_red: i32,
    u_green: i32,
    v_green: i32,
    u_blue: i32,
}

impl Colours {
    /// Those of a film of `size` points. One that does not say how its colours were made into
    /// numbers has those of television: old ones up to 576 rows, new ones above.
    fn of(said: &Said, size: (usize, usize)) -> Colours {
        // the parts of red and blue in the brightness (H.264 table E-5)
        let (red, blue) = match said.matrix {
            1 => (0.2126, 0.0722),
            4 => (0.30, 0.11),
            5 | 6 => (0.299, 0.114),
            7 => (0.212, 0.087),
            9 | 10 => (0.2627, 0.0593),
            _ if size.0 >= 1280 || size.1 > 576 => (0.2126, 0.0722),
            _ => (0.299, 0.114),
        };
        let (black, y, colour) = if said.full {
            (0, 1.0, 1.0)
        } else {
            (16, 255.0 / 219.0, 255.0 / 224.0)
        };
        let green = 1.0 - red - blue;
        let (of_red, of_blue) = (2.0 * (1.0 - red) * colour, 2.0 * (1.0 - blue) * colour);
        let fixed = |n: f64| (n * 65_536.0).round() as i32;
        Colours {
            black,
            y: fixed(y),
            v_red: fixed(of_red),
            u_green: fixed(of_blue * blue / green),
            v_green: fixed(of_red * red / green),
            u_blue: fixed(of_blue),
        }
    }

    /// One row; two points share a `u` and a `v`.
    fn row(&self, (y, u, v): (&[u8], &[u8], &[u8]), out: &mut [u8]) {
        let pairs = out.chunks_mut(8).zip(y.chunks(2)).zip(u.iter().zip(v));
        for ((out, y), (u, v)) in pairs {
            let (u, v) = (i32::from(*u) - 128, i32::from(*v) - 128);
            let (red, blue) = (self.v_red * v, self.u_blue * u);
            let green = self.u_green * u + self.v_green * v;
            for (out, y) in out.chunks_exact_mut(4).zip(y) {
                let y = (i32::from(*y) - self.black) * self.y + (1 << 15);
                let part = |n: i32| (n >> 16).clamp(0, 255) as u8;
                out.copy_from_slice(&[part(y + blue), part(y - green), part(y + red), 0xFF]);
            }
        }
    }
}

/// How a picture is turned: where its first row and its first column go, as steps to the right
/// and down (the first four numbers of a file's matrix without their size).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    row: (i8, i8),
    column: (i8, i8),
}

impl Default for Turn {
    fn default() -> Turn {
        Turn {
            row: (1, 0),
            column: (0, 1),
        }
    }
}

impl Turn {
    /// The turn a matrix `a b c d` stands for; upright for one that does more than turning by
    /// quarters and mirroring.
    pub(crate) fn of_matrix(matrix: [i32; 4]) -> Turn {
        let [a, b, c, d] = matrix.map(|n| n.signum() as i8);
        match (a, b, c, d) {
            (1 | -1, 0, 0, 1 | -1) | (0, 1 | -1, 1 | -1, 0) => Turn {
                row: (a, b),
                column: (c, d),
            },
            _ => Turn::default(),
        }
    }

    /// The turn by `degrees` against the clock; upright for all but quarters.
    pub(crate) fn against_the_clock(degrees: f64) -> Turn {
        Turn::of_matrix(match (degrees.round() as i32).rem_euclid(360) {
            90 => [0, -1, 1, 0],
            180 => [-1, 0, 0, -1],
            270 => [0, 1, -1, 0],
            _ => return Turn::default(),
        })
    }

    fn turned(self, picture: Picture) -> Picture {
        /// Points of a side of the squares that are moved one after another: near points stay
        /// near, so that a large picture turns quickly.
        const SQUARE: usize = 32;
        if self == Turn::default() {
            return picture;
        }
        let (w, h) = (picture.width as usize, picture.height as usize);
        let lying = self.row.0 == 0;
        let width = if lying { h } else { w };
        // how far one point to the right and one down leads in the turned picture
        let far = |(right, down): (i8, i8)| isize::from(right) + isize::from(down) * width as isize;
        let (across, down) = (far(self.row), far(self.column));
        // a step backwards begins at the far end
        let first = |step: isize, count: usize| match step {
            0.. => 0,
            _ => step * (1 - count as isize),
        };
        let start = first(across, w) + first(down, h);
        let mut xrgb = vec![0; picture.xrgb.len()];
        for top in (0..h).step_by(SQUARE) {
            for left in (0..w).step_by(SQUARE) {
                let right = (left + SQUARE).min(w);
                for y in top..(top + SQUARE).min(h) {
                    let row = &picture.xrgb[(y * w + left) * 4..(y * w + right) * 4];
                    let mut to = start + y as isize * down + left as isize * across;
                    for point in row.chunks_exact(4) {
                        let at = to as usize * 4;
                        xrgb[at..at + 4].copy_from_slice(point);
                        to += across;
                    }
                }
            }
        }
        let swap = |(w, h): (u32, u32)| if lying { (h, w) } else { (w, h) };
        let (width, height) = swap((picture.width, picture.height));
        Picture {
            width,
            height,
            shape: swap(picture.shape),
            xrgb,
        }
    }
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
