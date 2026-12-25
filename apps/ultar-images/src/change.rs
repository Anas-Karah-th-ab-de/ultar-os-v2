//! A picture turned, in another size or as a background: new pixels, the file itself is not
//! touched.

use crate::crop;
use crate::decode::Picture;
use crate::view::source;

/// `picture` turned by `turn` quarter turns clockwise, as the window shows it.
pub fn turned(picture: &Picture, turn: u8) -> Picture {
    if turn.is_multiple_of(4) {
        return picture.clone();
    }
    let size = (picture.width, picture.height);
    let (w, h) = if turn % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    };
    let rows = (0..h).flat_map(|v| (0..w).map(move |u| (u, v)));
    let pixels = rows.flat_map(|(u, v)| {
        let (x, y) = source(turn, size, u, v);
        picture.pixel(x, y)
    });
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    rgba.extend(pixels);
    Picture::new(w, h, rgba).unwrap_or_else(|| picture.clone())
}

/// `picture` in the size `w` × `h`, each pixel the mean of up to 3 × 3 of the pixels it covers;
/// what shines through stays so and gives no colour to its neighbours.
pub fn smaller(picture: &Picture, w: u32, h: u32) -> Picture {
    let (w, h) = (w.max(1), h.max(1));
    if (w, h) == (picture.width, picture.height) {
        return picture.clone();
    }
    let taps = (picture.width / w).clamp(1, 3);
    let source = |at: u32, long: u32, own: u32| {
        let at = u64::from(at) * u64::from(own) / (u64::from(long) * u64::from(taps));
        at.min(u64::from(own - 1)) as u32
    };
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut alpha) = ([0u32; 3], 0u32);
            for j in 0..taps {
                for i in 0..taps {
                    let u = source(x * taps + i, w, picture.width);
                    let v = source(y * taps + j, h, picture.height);
                    let p = picture.pixel(u, v).map(u32::from);
                    for (total, c) in sum.iter_mut().zip(p) {
                        *total += c * p[3];
                    }
                    alpha += p[3];
                }
            }
            let colour = sum.map(|c| (c / alpha.max(1)) as u8);
            rgba.extend_from_slice(&colour);
            rgba.push((alpha / (taps * taps)) as u8);
        }
    }
    Picture::new(w, h, rgba).unwrap_or_else(|| picture.clone())
}

/// `picture` in the size `w` × `h`, at least its own: between its pixels the colours run into
/// each other.
fn larger(picture: &Picture, w: u32, h: u32) -> Picture {
    // the two pixels beside a place, and how much of the second
    let between = |at: u32, long: u32, own: u32| {
        let at = (at as f32 + 0.5) * own as f32 / long as f32 - 0.5;
        let first = at.max(0.0) as u32;
        (
            first,
            (first + 1).min(own - 1),
            (at - first as f32).clamp(0.0, 1.0),
        )
    };
    let columns: Vec<_> = (0..w).map(|x| between(x, w, picture.width)).collect();
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let (v0, v1, down) = between(y, h, picture.height);
        for (u0, u1, across) in &columns {
            let corner = |u: u32, v: u32| picture.pixel(u, v).map(f32::from);
            let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
            let (a, b) = (corner(*u0, v0), corner(*u1, v0));
            let (c, d) = (corner(*u0, v1), corner(*u1, v1));
            rgba.extend((0..4).map(|i| {
                let above = mix(a[i], b[i], *across);
                let below = mix(c[i], d[i], *across);
                mix(above, below, down).round() as u8
            }));
        }
    }
    Picture::new(w, h, rgba).unwrap_or_else(|| picture.clone())
}

/// Whether the point `p` lies between the four corners (in their order around, either way).
pub fn within(corners: &[(f32, f32); 4], p: (f32, f32)) -> bool {
    let side = |i: usize| {
        let ((ax, ay), (bx, by)) = (corners[i], corners[(i + 1) % 4]);
        (bx - ax) * (p.1 - ay) - (by - ay) * (p.0 - ax)
    };
    let sides = [side(0), side(1), side(2), side(3)];
    sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
}

/// `picture` with every pixel between the corners of one of `marks` black: nothing of what was
/// there is left in it.
pub fn black(picture: &Picture, marks: &[[(f32, f32); 4]]) -> Picture {
    let (w, h) = (picture.width, picture.height);
    let mut rgba = picture.rgba().into_owned();
    for mark in marks {
        let range = |v: fn(&(f32, f32)) -> f32, long: u32| {
            let all = mark.map(|p| v(&p));
            let low = all
                .iter()
                .copied()
                .fold(f32::MAX, f32::min)
                .floor()
                .max(0.0) as u32;
            let high = all.iter().copied().fold(0.0, f32::max).ceil() as u32;
            low..high.min(long)
        };
        for y in range(|p| p.1, h) {
            for x in range(|p| p.0, w) {
                if within(mark, (x as f32 + 0.5, y as f32 + 0.5)) {
                    let at = (y as usize * w as usize + x as usize) * 4;
                    rgba[at..at + 4].copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
    }
    Picture::new(w, h, rgba).unwrap_or_else(|| picture.clone())
}

/// `picture`, turned by `turn` quarters, as it fills a background of `w` × `h` pixels: cut
/// evenly at two sides when its proportion is another, what shines through black. Red, green
/// and blue, row by row.
pub fn background(picture: &Picture, turn: u8, (w, h): (u32, u32)) -> Vec<u8> {
    let (w, h) = (w.max(1), h.max(1));
    let size = (picture.width, picture.height);
    let shown = if turn % 2 == 1 {
        (size.1, size.0)
    } else {
        size
    };
    let seen = crop::whole(shown, Some(w as f32 / h as f32));
    let part = crop::cut(picture, turn, seen);
    let part = turned(&part.unwrap_or_else(|| picture.clone()), turn);
    let part = if part.width >= w {
        smaller(&part, w, h)
    } else {
        larger(&part, w, h)
    };
    let on_black = |p: &[u8]| {
        let seen = u16::from(p[3]);
        [p[0], p[1], p[2]].map(|c| (u16::from(c) * seen / 255) as u8)
    };
    let pixels = part.rows().flat_map(|row| row.chunks_exact(4));
    pixels.flat_map(on_black).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 × 2 pixels, each its own number in the red part.
    fn numbers() -> Picture {
        let rgba = (1..=6u8).flat_map(|n| [n, 0, 0, 255]).collect();
        Picture::new(3, 2, rgba).unwrap()
    }

    fn reds(p: &Picture) -> (u32, u32, Vec<u8>) {
        let reds = p.rgba().chunks_exact(4).map(|c| c[0]).collect();
        (p.width, p.height, reds)
    }

    #[test]
    fn turning_goes_clockwise_and_four_turns_are_none() {
        let p = numbers();
        assert_eq!(reds(&turned(&p, 1)), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(reds(&turned(&p, 2)), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(reds(&turned(&p, 3)), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(turned(&p, 4), p);
    }

    #[test]
    fn a_smaller_picture_is_the_mean_and_clear_pixels_give_no_colour() {
        let row = |a: [u8; 4], b: [u8; 4]| [a, a, a, b, b, b].concat();
        let (red, blue, clear) = ([200, 0, 0, 255], [0, 0, 200, 255], [0, 255, 0, 0]);
        let top = row(red, blue).repeat(3);
        let low = row(clear, [100, 100, 100, 128]).repeat(3);
        let p = Picture::new(6, 6, [top, low].concat()).unwrap();
        let small = smaller(&p, 2, 2);
        assert_eq!(small.pixel(0, 0), red);
        assert_eq!(small.pixel(1, 0), blue);
        assert_eq!(small.pixel(0, 1)[3], 0);
        assert_eq!(small.pixel(1, 1), [100, 100, 100, 128]);
        // half red, half clear: red that shines through, not a darker one
        let mixed = Picture::new(2, 1, [red, clear].concat()).unwrap();
        assert_eq!(smaller(&mixed, 1, 1).pixel(0, 0), [200, 0, 0, 127]);
        assert_eq!(smaller(&p, 6, 6), p);
    }

    #[test]
    fn a_background_is_filled_from_the_middle_of_the_picture() {
        // the numbers 1 2 3 / 4 5 6 on a square: 2 and 5 … and of the turned picture as well
        let p = Picture::new(4, 2, (0..8u8).flat_map(|n| [n * 10, 0, 0, 255]).collect()).unwrap();
        let red = |rgb: &[u8]| rgb.chunks_exact(3).map(|c| c[0]).collect::<Vec<u8>>();
        assert_eq!(
            red(&background(&p, 0, (4, 2))),
            [0, 10, 20, 30, 40, 50, 60, 70]
        );
        assert_eq!(red(&background(&p, 0, (2, 2))), [10, 20, 50, 60]);
        assert_eq!(red(&background(&p, 1, (2, 2))), [50, 10, 60, 20]);
        // larger than the picture: its colours run into each other, the edges stay
        let two = Picture::new(2, 1, vec![0, 0, 0, 255, 200, 0, 0, 255]).unwrap();
        let wide = red(&background(&two, 0, (8, 4)));
        assert_eq!((wide.len(), wide[0], wide[7]), (32, 0, 200));
        assert!(wide[..8].windows(2).all(|w| w[0] <= w[1]) && wide[3] > 50 && wide[4] < 150);
        // what shines through is black, whatever colour it hides
        let clear = Picture::new(2, 2, [255, 255, 255, 0].repeat(4)).unwrap();
        assert!(background(&clear, 0, (6, 3)).iter().all(|c| *c == 0));
        assert_eq!(background(&clear, 0, (6, 3)).len(), 6 * 3 * 3);
    }
}
