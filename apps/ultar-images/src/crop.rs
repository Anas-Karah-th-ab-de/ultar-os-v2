//! The frame of a cut: a rectangle in the pixels of the picture as it is shown (turned),
//! pulled at its corners and edges or moved whole, free or in a fixed proportion, never
//! outside the picture. No input/output.

use crate::decode::Picture;
use crate::view::source;

/// Shortest side of a cut (or the picture's own, if that is shorter).
pub const MIN_SIDE: f32 = 16.0;

/// The proportions offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ratio {
    /// Any.
    #[default]
    Free,
    /// That of the picture.
    Picture,
    /// As wide as high.
    Square,
    /// 4:3, lying or upright as the picture is (so the next two).
    FourThree,
    /// 3:2.
    ThreeTwo,
    /// 16:9.
    Wide,
}

impl Ratio {
    /// All, in the order of the list.
    pub const ALL: [Ratio; 6] = [
        Ratio::Free,
        Ratio::Picture,
        Ratio::Square,
        Ratio::FourThree,
        Ratio::ThreeTwo,
        Ratio::Wide,
    ];

    /// Its name (a message key).
    pub fn key(self) -> &'static str {
        match self {
            Ratio::Free => "images.ratio.free",
            Ratio::Picture => "images.ratio.picture",
            Ratio::Square => "images.ratio.square",
            Ratio::FourThree => "images.ratio.four_three",
            Ratio::ThreeTwo => "images.ratio.three_two",
            Ratio::Wide => "images.ratio.wide",
        }
    }

    /// Width by height for a picture of `size`; `None`: free.
    pub fn of(self, size: (u32, u32)) -> Option<f32> {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let lying = match self {
            Ratio::Free => return None,
            Ratio::Picture => return Some(w / h),
            Ratio::Square => 1.0,
            Ratio::FourThree => 4.0 / 3.0,
            Ratio::ThreeTwo => 3.0 / 2.0,
            Ratio::Wide => 16.0 / 9.0,
        };
        Some(if h > w { 1.0 / lying } else { lying })
    }
}

/// The frame: x0, y0, x1, y1.
pub type Frame = [f32; 4];

/// The part of the frame that is held: −1 the start of an axis, 1 its end, 0 neither (both 0:
/// the whole frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    /// Along the rows.
    pub x: i8,
    /// Down the columns.
    pub y: i8,
}

/// The whole picture of `size`, or the largest part of it in the proportion `ratio`.
pub fn whole(size: (u32, u32), ratio: Option<f32>) -> Frame {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let Some(ratio) = ratio else {
        return [0.0, 0.0, w, h];
    };
    let (fw, fh) = if w / h > ratio {
        (h * ratio, h)
    } else {
        (w, w / ratio)
    };
    let (x, y) = ((w - fw) / 2.0, (h - fh) / 2.0);
    [x, y, x + fw, y + fh]
}

/// What the window pixel `at` holds of a frame that lies at `frame` in window pixels; a corner
/// or edge is held from `reach` pixels away.
pub fn grip(frame: Frame, at: (f32, f32), reach: f32) -> Option<Grip> {
    let side = |from: f32, to: f32, v: f32| {
        // a small frame keeps a middle by which it is moved
        let inner = reach.min((to - from) / 4.0);
        if v < from - reach || v > to + reach {
            None
        } else if v < from + inner {
            Some(-1)
        } else {
            Some(i8::from(v > to - inner))
        }
    };
    Some(Grip {
        x: side(frame[0], frame[2], at.0)?,
        y: side(frame[1], frame[3], at.1)?,
    })
}

/// `start` moved by `by` and kept in the picture.
fn moved(start: Frame, by: (f32, f32), size: (f32, f32)) -> Frame {
    let (w, h) = (start[2] - start[0], start[3] - start[1]);
    let x = (start[0] + by.0).clamp(0.0, (size.0 - w).max(0.0));
    let y = (start[1] + by.1).clamp(0.0, (size.1 - h).max(0.0));
    [x, y, x + w, y + h]
}

/// One axis pulled at `end` by `by`, not shorter than `least`, not beyond 0 or `most`.
fn pull(from: f32, to: f32, end: i8, by: f32, (least, most): (f32, f32)) -> (f32, f32) {
    match end {
        -1 => ((from + by).clamp(0.0, (to - least).max(0.0)), to),
        1 => (from, (to + by).clamp((from + least).min(most), most)),
        _ => (from, to),
    }
}

/// `start` after its `grip` went by `by` picture pixels; `ratio` keeps the proportion.
pub fn pulled(
    start: Frame,
    grip: Grip,
    by: (f32, f32),
    size: (u32, u32),
    ratio: Option<f32>,
) -> Frame {
    let whole = (size.0 as f32, size.1 as f32);
    if grip.x == 0 && grip.y == 0 {
        return moved(start, by, whole);
    }
    let least = (MIN_SIDE.min(whole.0), MIN_SIDE.min(whole.1));
    let (x0, x1) = pull(start[0], start[2], grip.x, by.0, (least.0, whole.0));
    let (y0, y1) = pull(start[1], start[3], grip.y, by.1, (least.1, whole.1));
    let Some(ratio) = ratio else {
        return [x0, y0, x1, y1];
    };
    // the side pulled further decides; the corner (or the middle of the edge) opposite stays
    let (w, h) = (x1 - x0, y1 - y0);
    let wide = match (grip.x, grip.y) {
        (0, _) => h * ratio,
        (_, 0) => w,
        _ => w.max(h * ratio),
    };
    let room = |end: i8, from: f32, to: f32, most: f32| match end {
        -1 => to,
        1 => most - from,
        // both ways from the middle
        _ => 2.0 * ((from + to) / 2.0).min(most - (from + to) / 2.0),
    };
    let most = room(grip.x, start[0], start[2], whole.0)
        .min(room(grip.y, start[1], start[3], whole.1) * ratio);
    let w = wide.min(most).max(least.0.min(most));
    let h = w / ratio;
    let place = |end: i8, from: f32, to: f32, long: f32| match end {
        -1 => (to - long, to),
        1 => (from, from + long),
        _ => ((from + to - long) / 2.0, (from + to + long) / 2.0),
    };
    let (x0, x1) = place(grip.x, start[0], start[2], w);
    let (y0, y1) = place(grip.y, start[1], start[3], h);
    [x0, y0, x1, y1]
}

/// The frame when the picture, `high` pixels high until now, is turned a quarter clockwise.
pub fn turned(frame: Frame, high: f32) -> Frame {
    [high - frame[3], frame[0], high - frame[1], frame[2]]
}

/// The whole pixels of the frame: x, y, width, height.
pub fn pixels(frame: Frame, size: (u32, u32)) -> (u32, u32, u32, u32) {
    let axis = |from: f32, to: f32, most: u32| {
        let a = (from.round().max(0.0) as u32).min(most.saturating_sub(1));
        let b = (to.round().max(0.0) as u32).clamp(a + 1, most.max(a + 1));
        (a, b - a)
    };
    let (x, w) = axis(frame[0], frame[2], size.0);
    let (y, h) = axis(frame[1], frame[3], size.1);
    (x, y, w, h)
}

/// The part of `picture`, shown turned by `turn` quarters, that the frame holds. It lies in the
/// file's direction as the picture did: shown turned the same way it is what the frame showed.
pub fn cut(picture: &Picture, turn: u8, frame: Frame) -> Option<Picture> {
    let size = (picture.width, picture.height);
    let shown = if turn % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    };
    let (x, y, w, h) = pixels(frame, shown);
    let a = source(turn, size, x, y);
    let b = source(turn, size, x + w - 1, y + h - 1);
    let long = (a.0.abs_diff(b.0) + 1, a.1.abs_diff(b.1) + 1);
    picture.part(a.0.min(b.0), a.1.min(b.1), long.0, long.1)
}

/// Paints the frame (window pixels) over the rendered area (blue, green, red, opaque): what is
/// cut away gets dark, thirds are drawn thin, the frame and its corners in `colour`.
pub fn paint(data: &mut [u8], area: (u32, u32), frame: Frame, scale: f32, colour: [u8; 3]) {
    let (aw, ah) = (area.0 as i64, area.1 as i64);
    let f = frame.map(|v| v.round() as i64);
    let thick = (2.0 * scale).round().max(1.0) as i64;
    let corner = (18.0 * scale).round() as i64;
    let thirds = |from: i64, to: i64| [from + (to - from) / 3, from + 2 * (to - from) / 3];
    let (tx, ty) = (thirds(f[0], f[2]), thirds(f[1], f[3]));
    for y in 0..ah {
        for x in 0..aw {
            let at = ((y * aw + x) * 4) as usize;
            let Some(px) = data.get_mut(at..at + 3) else {
                return;
            };
            if x < f[0] || x >= f[2] || y < f[1] || y >= f[3] {
                px.iter_mut()
                    .for_each(|c| *c = (u16::from(*c) * 2 / 5) as u8);
                continue;
            }
            // how far from the nearest edge
            let (dx, dy) = ((x - f[0]).min(f[2] - 1 - x), (y - f[1]).min(f[3] - 1 - y));
            let bold = dx.min(dy) < 2 * thick && dx.max(dy) < corner;
            if dx.min(dy) < thick || bold {
                px.copy_from_slice(&[colour[2], colour[1], colour[0]]);
            } else if tx.contains(&x) || ty.contains(&y) {
                px.iter_mut().for_each(|c| *c = c.midpoint(255));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (400, 200);

    fn near(a: Frame, b: Frame) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    #[test]
    fn the_first_frame_is_the_largest_in_its_proportion() {
        assert_eq!(whole(SIZE, None), [0.0, 0.0, 400.0, 200.0]);
        assert_eq!(
            whole(SIZE, Ratio::Square.of(SIZE)),
            [100.0, 0.0, 300.0, 200.0]
        );
        // an upright picture gets the upright proportion
        let upright = (200, 400);
        assert_eq!(Ratio::Wide.of(upright), Some(9.0 / 16.0));
        assert!(near(
            whole(upright, Ratio::FourThree.of(upright)),
            [0.0, 66.667, 200.0, 333.333]
        ));
        assert_eq!(Ratio::Picture.of(SIZE), Some(2.0));
    }

    #[test]
    fn corners_edges_and_the_middle_are_told_apart() {
        let frame = [100.0, 100.0, 300.0, 200.0];
        let at = |x, y| grip(frame, (x, y), 20.0).map(|g| (g.x, g.y));
        assert_eq!(at(95.0, 95.0), Some((-1, -1)));
        assert_eq!(at(310.0, 150.0), Some((1, 0)));
        assert_eq!(at(200.0, 215.0), Some((0, 1)));
        assert_eq!(at(200.0, 150.0), Some((0, 0)));
        assert_eq!(at(200.0, 60.0), None);
        // a tiny frame can still be moved by its middle
        let tiny = [100.0, 100.0, 116.0, 116.0];
        let middle = grip(tiny, (108.0, 108.0), 20.0);
        assert_eq!(middle, Some(Grip { x: 0, y: 0 }));
    }

    #[test]
    fn pulling_stays_in_the_picture_and_above_the_least_size() {
        let f = [100.0, 50.0, 300.0, 150.0];
        let corner = Grip { x: 1, y: 1 };
        assert_eq!(
            pulled(f, corner, (20.0, -30.0), SIZE, None),
            [100.0, 50.0, 320.0, 120.0]
        );
        assert_eq!(
            pulled(f, corner, (999.0, 999.0), SIZE, None),
            [100.0, 50.0, 400.0, 200.0]
        );
        assert_eq!(
            pulled(f, corner, (-999.0, -999.0), SIZE, None),
            [100.0, 50.0, 116.0, 66.0]
        );
        let start = Grip { x: -1, y: 0 };
        assert_eq!(
            pulled(f, start, (-999.0, 70.0), SIZE, None),
            [0.0, 50.0, 300.0, 150.0]
        );
        let first = Grip { x: -1, y: -1 };
        assert_eq!(
            pulled(f, first, (999.0, 999.0), SIZE, None),
            [284.0, 134.0, 300.0, 150.0]
        );
        // moved whole: its size stays
        let body = Grip { x: 0, y: 0 };
        assert_eq!(
            pulled(f, body, (999.0, -999.0), SIZE, None),
            [200.0, 0.0, 400.0, 100.0]
        );
    }

    #[test]
    fn a_fixed_proportion_is_kept_at_every_grip() {
        let f = [100.0, 50.0, 200.0, 150.0];
        for x in -1..=1i8 {
            for y in -1..=1i8 {
                for by in [(35.0, 10.0), (-60.0, 5.0), (999.0, 999.0), (-999.0, -999.0)] {
                    let r = pulled(f, Grip { x, y }, by, SIZE, Some(1.0));
                    let (w, h) = (r[2] - r[0], r[3] - r[1]);
                    assert!((w - h).abs() < 0.01, "{x} {y} {by:?}: {r:?}");
                    let inside = r[0] >= -0.01 && r[1] >= -0.01 && r[2] <= 400.01 && r[3] <= 200.01;
                    assert!(inside && w >= 15.99, "{x} {y} {by:?}: {r:?}");
                }
            }
        }
        // the corner opposite to the one pulled stays
        let r = pulled(f, Grip { x: -1, y: -1 }, (-20.0, 0.0), SIZE, Some(1.0));
        assert!(near(r, [80.0, 30.0, 200.0, 150.0]), "{r:?}");
    }

    #[test]
    fn the_cut_takes_the_pixels_as_they_are_shown() {
        // 3 × 2 pixels numbered row by row
        let rgba = (1..=6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        let p = Picture::new(3, 2, rgba).unwrap();
        let reds = |p: &Picture| p.rgba().chunks_exact(4).map(|c| c[0]).collect::<Vec<u8>>();
        let part = cut(&p, 0, [1.0, 0.0, 3.0, 1.0]).unwrap();
        assert_eq!((part.width, part.height, reds(&part)), (2, 1, vec![2, 3]));
        // turned a quarter it is shown as 4 1 / 5 2 / 6 3; the frame holds the last two rows
        let part = cut(&p, 1, [0.0, 1.0, 2.0, 3.0]).unwrap();
        assert_eq!(
            (part.width, part.height, reds(&part)),
            (2, 2, vec![2, 3, 5, 6])
        );
        let shown = crate::change::turned(&part, 1);
        assert_eq!(reds(&shown), [5, 2, 6, 3]);
        // a cut of a cut; the frame before and after a turn holds the same part
        let one = cut(&part, 0, [1.0, 1.0, 2.0, 2.0]).unwrap();
        assert_eq!(reds(&one), [6]);
        assert_eq!(turned([1.0, 0.0, 3.0, 1.0], 2.0), [1.0, 1.0, 2.0, 3.0]);
        assert_eq!(
            pixels([2.6, 0.2, 2.7, 0.3], (3, 2)),
            (2, 0, 1, 1),
            "never nothing"
        );
    }

    #[test]
    fn what_is_cut_away_is_painted_dark() {
        let mut data = vec![200u8; 40 * 40 * 4];
        paint(
            &mut data,
            (40, 40),
            [10.0, 10.0, 30.0, 30.0],
            1.0,
            [1, 2, 3],
        );
        let at = |x: usize, y: usize| data[(y * 40 + x) * 4];
        assert_eq!(at(5, 5), 80);
        assert_eq!(at(10, 20), 3, "the frame (blue comes first)");
        assert_eq!(at(20, 21), 200, "the part that stays is as it was");
    }
}
