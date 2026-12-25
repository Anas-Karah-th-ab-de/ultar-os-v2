//! A subtitle that is a picture, over the film: fitted to the window once per line, then laid over
//! every picture of the film while the line lasts.
//!
//! The places of such a subtitle count on the film as the disc had it. A film packed later is
//! often smaller, without its black bars, or no longer stretched as a DVD's: the canvas is laid
//! around the middle of the film so that the wider side of the two fits.

use crate::frame::fit;
use ultar_playback::pictures::{Drawn, Patch};

/// Lines are never smaller than on a film picture of this height (points): on a phone upright a
/// film is so low that its subtitles could not be read.
const LEAST_HEIGHT: f32 = 360.0;
/// Room left beside a line that was made larger, as a part of the window's width.
const BESIDE: f32 = 0.02;

/// A picture in the window: its place and size in pixels, blue, green and red already multiplied
/// with how opaque they are, then that.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    bgra: Vec<u8>,
}

/// A place and a size in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// How wide the picture of the disc was shown against its height. The pictures of a DVD are
/// stored narrower than they are shown: as 16:9 or as 4:3, whichever the film is nearer to.
fn shape(canvas: (u32, u32), film: (u32, u32)) -> f32 {
    let ratio = |(w, h): (u32, u32)| w as f32 / h.max(1) as f32;
    let dvd = (700..=720).contains(&canvas.0) && [480, 486, 576].contains(&canvas.1);
    if !dvd || (ratio(canvas) / ratio(film) - 1.0).abs() < 0.03 {
        // (a film with the very pixels of the disc is shown as they are)
        return ratio(canvas);
    }
    if ratio(film) > 1.5 {
        16.0 / 9.0
    } else {
        4.0 / 3.0
    }
}

/// Where the whole canvas lies when `film` is shown in `area`.
fn canvas_in(canvas: (u32, u32), film: (u32, u32), area: (u32, u32)) -> Area {
    let (x, y, w, h) = fit(film, area);
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let shape = shape(canvas, film);
    let (wide, high) = match w / h >= shape {
        true => (w, w / shape),
        false => (h * shape, h),
    };
    Area {
        x: x + (w - wide) / 2.0,
        y: y + (h - high) / 2.0,
        w: wide,
        h: high,
    }
}

/// Where `patch` lies: at its place on the canvas, larger when it could not be read there, and
/// inside the window.
fn place(patch: &Patch, canvas: (u32, u32), on: Area, area: (u32, u32), scale: f32) -> Area {
    let (sx, sy) = (on.w / canvas.0 as f32, on.h / canvas.1 as f32);
    let (w, h) = (patch.width as f32 * sx, patch.height as f32 * sy);
    let (aw, ah) = (area.0 as f32, area.1 as f32);
    let most = (aw * (1.0 - 2.0 * BESIDE) / w).min(ah / 2.0 / h);
    let larger = (LEAST_HEIGHT * scale / on.h).min(most).max(1.0);
    let (x, y) = (on.x + patch.x as f32 * sx, on.y + patch.y as f32 * sy);
    // it grows from its middle, and away from the edge it stands at
    let low = patch.y + patch.height / 2 > canvas.1 / 2;
    let y = if low { y - h * (larger - 1.0) } else { y };
    let (x, w, h) = (x - w * (larger - 1.0) / 2.0, w * larger, h * larger);
    Area {
        x: x.min(aw - w).max(0.0),
        y: y.min(ah - h).max(0.0),
        w: w.min(aw),
        h: h.min(ah),
    }
}

/// What `drawn` looks like over `film` in a picture area of `area` pixels, `scale` of them to a
/// point.
pub fn fitted(drawn: &Drawn, film: (u32, u32), area: (u32, u32), scale: f32) -> Vec<Overlay> {
    let on = canvas_in(drawn.canvas, film, area);
    let one = |patch: &Patch| {
        let at = place(patch, drawn.canvas, on, area, scale);
        let (width, height) = (at.w.round() as usize, at.h.round() as usize);
        (width > 0 && height > 0).then(|| Overlay {
            x: (at.x.round() as usize).min(area.0 as usize - width.min(area.0 as usize)),
            y: (at.y.round() as usize).min(area.1 as usize - height.min(area.1 as usize)),
            width,
            height,
            bgra: resized(patch, width, height),
        })
    };
    drawn.patches.iter().filter_map(one).collect()
}

/// For each of `to` pixels the pixels of `from` it is made of and how much each counts.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.0);
    let one = |i: usize| {
        let middle = (i as f32 + 0.5) * ratio - 0.5;
        let first = (middle - reach).ceil().max(0.0) as usize;
        let last = ((middle + reach).floor().max(0.0) as usize).min(from - 1);
        let first = first.min(last);
        let weight = |p: usize| (1.0 - (p as f32 - middle).abs() / reach).max(0.0);
        let all: Vec<f32> = (first..=last).map(weight).collect();
        let sum: f32 = all.iter().sum();
        match sum > 0.0 {
            true => (first, all.iter().map(|w| w / sum).collect()),
            false => (first, vec![1.0]),
        }
    };
    (0..to).map(one).collect()
}

/// `patch` in another size: smooth, its colours multiplied with how opaque they are (else the
/// colour of a clear pixel would shine through at the edges).
fn resized(patch: &Patch, width: usize, height: usize) -> Vec<u8> {
    let (pw, ph) = (patch.width as usize, patch.height as usize);
    let across = weights(pw, width);
    let mut rows = vec![[0.0f32; 4]; width * ph];
    for (y, row) in patch.bgra.chunks_exact(pw * 4).enumerate() {
        for (x, (first, part)) in across.iter().enumerate() {
            let sum = &mut rows[y * width + x];
            for (pixel, weight) in row[first * 4..].chunks_exact(4).zip(part) {
                let alpha = f32::from(pixel[3]) * weight;
                for c in 0..3 {
                    sum[c] += f32::from(pixel[c]) * alpha / 255.0;
                }
                sum[3] += alpha;
            }
        }
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for (first, part) in weights(ph, height) {
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for (i, weight) in part.iter().enumerate() {
                let pixel = rows[(first + i) * width + x];
                (0..4).for_each(|c| sum[c] += pixel[c] * weight);
            }
            out.extend(sum.map(|c| c.round() as u8));
        }
    }
    out
}

/// Lays `over` onto the canvas `out` of `area` pixels.
pub fn lay(out: &mut [u8], area: (u32, u32), over: &Overlay) {
    let (aw, ah) = (area.0 as usize, area.1 as usize);
    let wide = over.width.min(aw.saturating_sub(over.x));
    for y in 0..over.height.min(ah.saturating_sub(over.y)) {
        let from = &over.bgra[y * over.width * 4..][..wide * 4];
        let to = ((over.y + y) * aw + over.x) * 4;
        let Some(row) = out.get_mut(to..to + wide * 4) else {
            return;
        };
        for (under, pixel) in row.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
            let clear = 255 - u32::from(pixel[3]);
            for c in 0..3 {
                let shines = (u32::from(under[c]) * clear + 127) / 255;
                under[c] = (u32::from(pixel[c]) + shines).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white(x: u32, y: u32, width: u32, height: u32) -> Patch {
        Patch {
            x,
            y,
            width,
            height,
            bgra: vec![255; (width * height * 4) as usize],
        }
    }

    /// Where a line of a disc's film comes to lie: x, y, width, height.
    fn put(canvas: (u32, u32), line: [u32; 4], film: (u32, u32), area: (u32, u32)) -> [usize; 4] {
        let [x, y, w, h] = line;
        let patches = vec![white(x, y, w, h)];
        let over = fitted(&Drawn { canvas, patches }, film, area, 1.0);
        let [o] = over.as_slice() else { panic!() };
        [o.x, o.y, o.width, o.height]
    }

    const HD: (u32, u32) = (1920, 1080);

    #[test]
    fn a_line_keeps_its_place_on_the_film() {
        let line = [480, 960, 960, 60];
        for (film, area, wanted) in [
            // the film as the disc had it, at half its size; the same with ground around it
            (HD, (960, 540), [240, 480, 480, 30]),
            (HD, (960, 740), [240, 580, 480, 30]),
            // without its black bars: the line stands below the film, as on the disc …
            ((1920, 800), (960, 740), [240, 580, 480, 30]),
            // … and moves up where there is no room below it
            ((1920, 800), (960, 400), [240, 370, 480, 30]),
            // a film cut to its middle: the canvas is wider than it
            ((1440, 1080), (720, 540), [120, 480, 480, 30]),
        ] {
            assert_eq!(put(HD, line, film, area), wanted, "{film:?} {area:?}");
        }
    }

    #[test]
    fn a_dvds_film_was_wider_than_its_pixels() {
        let line = [180, 500, 360, 36];
        for (film, area, wanted) in [
            ((1024, 576), (1024, 576), [256, 500, 512, 36]),
            ((768, 576), (768, 576), [192, 500, 384, 36]),
            // cut to 2.35:1 it still counts on 16:9
            ((1024, 436), (1024, 576), [256, 500, 512, 36]),
            // the pixels of the disc shown as they are
            ((720, 576), (720, 576), [180, 500, 360, 36]),
        ] {
            let seen = put((720, 576), line, film, area);
            assert_eq!(seen, wanted, "{film:?} {area:?}");
        }
    }

    #[test]
    fn on_a_low_film_a_line_is_made_larger() {
        // a phone upright: the film is 202 high, the line would be 11 high
        let phone = (360, 600);
        let [x, y, w, h] = put(HD, [480, 960, 960, 60], HD, phone);
        assert!((19..=21).contains(&h), "{h} high");
        assert!((300..=346).contains(&w), "{w} wide");
        assert!((359..=361).contains(&(x * 2 + w)), "in the middle: {x}");
        // it grows away from the edge: its foot stays where it was
        assert!((388..=391).contains(&(y + h)), "{}", y + h);
        let [_, top, _, high] = put(HD, [480, 60, 960, 60], HD, phone);
        assert!((209..=211).contains(&top) && high == h, "{top}");
    }

    #[test]
    fn a_line_shines_through_as_much_as_it_says() {
        let mut half = white(0, 0, 2, 1);
        // a clear black pixel beside a half opaque red one
        half.bgra = vec![0, 0, 0, 0, 0, 0, 255, 128];
        let same = resized(&half, 2, 1);
        assert_eq!(same, [0, 0, 0, 0, 0, 0, 128, 128]);
        let over = Overlay {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
            bgra: same,
        };
        let mut out = vec![100; 3 * 2 * 4];
        lay(&mut out, (3, 2), &over);
        assert_eq!(&out[16..20], [100; 4], "clear");
        assert_eq!(&out[20..24], [50, 50, 178, 100]);
        assert!(out[..16].iter().all(|b| *b == 100));
        // larger: no dark edge around what is white
        let mut edge = white(0, 0, 4, 1);
        edge.bgra[..8].copy_from_slice(&[0; 8]);
        for pixel in resized(&edge, 9, 3).chunks(4) {
            // white, more or less opaque
            assert_eq!([pixel[0]; 2], [pixel[1], pixel[3]]);
        }
        // smaller: every pixel counts
        let mut fine = white(0, 0, 8, 1);
        fine.bgra[..4].fill(0);
        assert!(resized(&fine, 1, 1)[3] > 200);
        // never outside of the window
        lay(&mut [0; 4], (1, 1), &over);
    }
}
