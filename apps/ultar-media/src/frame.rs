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

/// `picture` painted into an `area`-sized canvas (blue, green, red, unused), nearest pixel.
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
    let columns: Vec<usize> = (0..w).map(|x| (x * pw / w.max(1)) * 4).collect();
    for y in 0..h {
        let from = (y * ph / h.max(1)) * pw * 4;
        let to = ((y0 + y) * aw + x0) * 4;
        for (x, column) in columns.iter().enumerate() {
            let source = from + column;
            out[to + x * 4..to + x * 4 + 4].copy_from_slice(&picture.xrgb[source..source + 4]);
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
}
