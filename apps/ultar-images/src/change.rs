//! A picture turned or cut: new pixels, the file itself is not touched.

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
    let mut rgba = Vec::with_capacity(picture.rgba.len());
    for v in 0..h {
        for u in 0..w {
            let (x, y) = source(turn, size, u, v);
            let at = (y as usize * size.0 as usize + x as usize) * 4;
            rgba.extend_from_slice(&picture.rgba[at..at + 4]);
        }
    }
    Picture {
        width: w,
        height: h,
        rgba,
    }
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
        let reds = p.rgba.chunks_exact(4).map(|c| c[0]).collect();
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
}
