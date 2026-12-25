//! A video picture in the window: as large as the area allows without cutting or stretching,
//! centred, the rest in the window's ground colour.

use ultar_playback::Picture;

/// Where a `picture`-sized picture stands in `area`: x, y, width, height in pixels.
pub fn fit(picture: (u32, u32), area: (u32, u32)) -> (u32, u32, u32, u32) {
    let (pw, ph) = (u64::from(picture.0.max(1)), u64::from(picture.1.max(1)));
    let (aw, ah) = (u64::from(area.0), u64::from(area.1));
    // the wider of the two decides which edge is filled
    let (w, h) = if pw * ah >= ph * aw {
        (aw, (aw * ph / pw).max(1).min(ah))
    } else {
        ((ah * pw / ph).max(1).min(aw), ah)
    };
    (
        ((aw - w) / 2) as u32,
        ((ah - h) / 2) as u32,
        w as u32,
        h as u32,
    )
}

/// The largest area (points) painted with care; on a larger one the points are so small that
/// the nearest will do, and there is no time for more.
const CARE: usize = 2560 * 1440;

/// Where each of `to` points of a row lies on a row of `from`: the point before it, and how far
/// it is to the next one (of 256; without `care` on the nearest point).
fn places(from: usize, to: usize, care: bool) -> Vec<(usize, u32)> {
    let place = |n: usize| {
        // middle on middle
        let middle = ((2 * n + 1) * from * 128 / to).saturating_sub(128);
        let place = middle.min((from - 1) * 256);
        let place = if care { place } else { (place + 128) & !255 };
        (place / 256, (place % 256) as u32)
    };
    (0..to).map(place).collect()
}

/// The colour `part` of 256 on the way from `a` to `b` (two of the four bytes at once).
fn between(a: u32, b: u32, part: u32) -> u32 {
    const TWO: u32 = 0x00FF_00FF;
    if part == 0 {
        return a;
    }
    let mix = |a: u32, b: u32| ((a & TWO) * (256 - part) + (b & TWO) * part) >> 8 & TWO;
    mix(a, b) | mix(a >> 8, b >> 8) << 8
}

/// `picture` painted into an `area`-sized canvas (blue, green, red, unused): each point between
/// the four of the picture around it, so that lines and letters stay whole at any size.
pub fn render(picture: &Picture, area: (u32, u32), ground: [u8; 3]) -> Vec<u8> {
    let (aw, ah) = (area.0 as usize, area.1 as usize);
    let pixel = [ground[2], ground[1], ground[0], 0xFF];
    let mut out: Vec<u8> = std::iter::repeat_n(pixel, aw * ah).flatten().collect();
    let (pw, ph) = (picture.width as usize, picture.height as usize);
    if pw == 0 || ph == 0 || picture.xrgb.len() < pw * ph * 4 {
        return out;
    }
    let (x0, y0, w, h) = fit(picture.shape, area);
    let (x0, y0, w, h) = (x0 as usize, y0 as usize, w as usize, h as usize);
    let care = w * h <= CARE;
    let columns = places(pw, w, care);
    // two rows of the picture as wide as they are painted: an even and an odd one
    let mut rows = [(usize::MAX, vec![0u32; w]), (usize::MAX, vec![0u32; w])];
    for (y, (row, down)) in places(ph, h, care).into_iter().enumerate() {
        let next = (row + 1).min(ph - 1);
        for row in [row, next] {
            let (kept, points) = &mut rows[row % 2];
            if std::mem::replace(kept, row) == row {
                continue;
            }
            let line = &picture.xrgb[row * pw * 4..][..pw * 4];
            let at = |x: usize| {
                let point = line[x * 4..].first_chunk();
                point.map_or(0, |p| u32::from_le_bytes(*p))
            };
            for (point, (x, right)) in points.iter_mut().zip(&columns) {
                *point = between(at(*x), at((x + 1).min(pw - 1)), *right);
            }
        }
        let line = &mut out[((y0 + y) * aw + x0) * 4..][..w * 4];
        let points = rows[row % 2].1.iter().zip(&rows[next % 2].1);
        for (out, (upper, lower)) in line.chunks_exact_mut(4).zip(points) {
            out.copy_from_slice(&between(*upper, *lower, down).to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fills_one_edge_and_is_centred() {
        assert_eq!(fit((64, 48), (640, 640)), (0, 80, 640, 480));
        assert_eq!(fit((48, 64), (640, 640)), (80, 0, 480, 640));
        assert_eq!(fit((1920, 1080), (360, 400)), (0, 99, 360, 202));
        assert_eq!(fit((0, 0), (10, 10)).2, 10);
    }

    #[test]
    fn the_rest_is_the_ground() {
        let picture = Picture {
            width: 2,
            height: 1,
            shape: (2, 1),
            xrgb: vec![1, 2, 3, 0xFF, 4, 5, 6, 0xFF],
        };
        let out = render(&picture, (4, 4), [9, 8, 7]);
        assert_eq!(out.len(), 64);
        assert_eq!(&out[..4], [7, 8, 9, 0xFF], "above the picture: ground");
        // the picture: 4 wide, 2 high, from row 1
        assert_eq!(&out[16..20], [1, 2, 3, 0xFF]);
        assert_eq!(&out[28..32], [4, 5, 6, 0xFF]);
        // a picture whose bytes are short is not painted (never out of bounds)
        let short = Picture {
            width: 9,
            height: 9,
            shape: (9, 9),
            xrgb: vec![0; 8],
        };
        assert_eq!(render(&short, (2, 2), [0, 0, 0]).len(), 16);
        // points that are twice as wide as high: the picture fills four times its width
        let wide = Picture {
            width: 1,
            height: 1,
            shape: (2, 1),
            xrgb: vec![1, 2, 3, 0xFF],
        };
        let out = render(&wide, (4, 4), [9, 8, 7]);
        assert_eq!(&out[..4], [7, 8, 9, 0xFF], "above it");
        assert!(out[16..48].chunks(4).all(|p| p == [1, 2, 3, 0xFF]));
    }

    /// A black picture with one white row or column, painted smaller: the line may get thinner,
    /// but wherever it stands it is still there.
    #[test]
    fn a_thin_line_stays_at_every_size() {
        for (n, across) in (0..32).map(|n| (n / 2, n % 2 == 0)) {
            let line = |i: usize| if across { i / 16 == n } else { i % 16 == n };
            let point = |i: usize| [if line(i) { 0xFF } else { 0 }; 4];
            let picture = Picture {
                width: 16,
                height: 16,
                shape: (16, 16),
                xrgb: (0..256).flat_map(point).collect(),
            };
            let same = render(&picture, (16, 16), [0; 3]);
            assert!(same == picture.xrgb, "{n}: as it is at its own size");
            let small = render(&picture, (10, 10), [0; 3]);
            for step in 0..10 {
                let at = |i: usize| if across { i * 10 + step } else { step * 10 + i };
                let most = (0..10).map(|i| small[at(i) * 4]).max();
                assert!(most > Some(60), "{n} {across} {step}: {most:?}");
            }
        }
    }

    #[test]
    fn a_very_large_area_takes_the_nearest_point() {
        let picture = Picture {
            width: 2,
            height: 1,
            shape: (2, 1),
            xrgb: vec![0, 0, 0, 0xFF, 200, 200, 200, 0xFF],
        };
        let kinds = |area: (u32, u32)| {
            let mut blue: Vec<u8> = render(&picture, area, [0; 3]);
            blue = blue.chunks(4).map(|p| p[0]).collect();
            blue.sort_unstable();
            blue.dedup();
            blue.len()
        };
        assert!(kinds((400, 200)) > 100, "between the two");
        assert_eq!(kinds((2720, 1360)), 2);
    }
}
