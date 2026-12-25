//! A picture turned or made smaller: new pixels, the file itself is not touched.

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
}
