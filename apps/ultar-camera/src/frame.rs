//! A decoded camera picture (red, green, blue per pixel) and its place in the window.

/// Largest side of a picture the app holds.
pub const MAX_SIDE: u32 = 8192;

/// One picture: `w` x `h` pixels, three bytes each (red, green, blue), row after row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frame {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// The pixels.
    pub rgb: Vec<u8>,
}

impl Frame {
    /// A picture from its pixels; `None` when size and data do not fit.
    pub fn new(w: u32, h: u32, rgb: Vec<u8>) -> Option<Frame> {
        let ok = (1..=MAX_SIDE).contains(&w)
            && (1..=MAX_SIDE).contains(&h)
            && rgb.len() == w as usize * h as usize * 3;
        ok.then_some(Frame { w, h, rgb })
    }

    /// The picture in a JPEG (with its Huffman tables); `None`: not a picture.
    pub fn from_jpeg(jpeg: &[u8]) -> Option<Frame> {
        let cursor = zune_jpeg::zune_core::bytestream::ZCursor::new(jpeg);
        let mut d = zune_jpeg::JpegDecoder::new(cursor);
        let rgb = d.decode().ok()?;
        let (w, h) = d.dimensions()?;
        Frame::new(u32::try_from(w).ok()?, u32::try_from(h).ok()?, rgb)
    }

    /// The pixel at (`x`, `y`).
    pub fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = (y as usize * self.w as usize + x as usize) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    /// Brightness of every pixel (0..=255).
    pub fn gray(&self) -> Vec<u8> {
        self.rgb.chunks_exact(3).map(luma).collect()
    }

    /// The picture as a JPEG of `quality` (1..=100); gray pictures (`gray`) take a third.
    pub fn to_jpeg(&self, quality: u8, gray: bool) -> Option<Vec<u8>> {
        let (w, h) = (u16::try_from(self.w).ok()?, u16::try_from(self.h).ok()?);
        let mut out = Vec::new();
        let enc = jpeg_encoder::Encoder::new(&mut out, quality);
        if gray {
            enc.encode(&self.gray(), w, h, jpeg_encoder::ColorType::Luma)
                .ok()?;
        } else {
            enc.encode(&self.rgb, w, h, jpeg_encoder::ColorType::Rgb)
                .ok()?;
        }
        Some(out)
    }
}

/// Brightness of one pixel (integer weights of red, green, blue).
pub fn luma(p: &[u8]) -> u8 {
    ((u32::from(p[0]) * 77 + u32::from(p[1]) * 150 + u32::from(p[2]) * 29) >> 8) as u8
}

/// Where a picture sits inside an area of the window (pixels of the window).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    /// Left edge of the picture in the area.
    pub x: u32,
    /// Top edge of the picture in the area.
    pub y: u32,
    /// Width of the picture in the area.
    pub w: u32,
    /// Height of the picture in the area.
    pub h: u32,
}

/// The largest placement of a picture of size `pic` inside `area`, proportions kept, centred.
pub fn fit(pic: (u32, u32), area: (u32, u32)) -> Fit {
    let (pw, ph) = (pic.0.max(1), pic.1.max(1));
    let (aw, ah) = (area.0.max(1), area.1.max(1));
    let scale = (aw as f32 / pw as f32).min(ah as f32 / ph as f32);
    let w = ((pw as f32 * scale).round() as u32).clamp(1, aw);
    let h = ((ph as f32 * scale).round() as u32).clamp(1, ah);
    Fit {
        x: (aw - w) / 2,
        y: (ah - h) / 2,
        w,
        h,
    }
}

/// The picture scaled into an area of `area` pixels (blue, green, red, opaque), the rest filled
/// with `ground`.
pub fn render(frame: &Frame, area: (u32, u32), ground: [u8; 3]) -> Vec<u8> {
    let (aw, ah) = (area.0.max(1) as usize, area.1.max(1) as usize);
    let mut out = Vec::with_capacity(aw * ah * 4);
    for _ in 0..aw * ah {
        out.extend_from_slice(&[ground[2], ground[1], ground[0], 255]);
    }
    let f = fit((frame.w, frame.h), (aw as u32, ah as u32));
    let (sw, sh) = (frame.w as usize, frame.h as usize);
    for dy in 0..f.h as usize {
        let sy = (dy * sh / f.h as usize).min(sh - 1);
        let row = ((f.y as usize + dy) * aw + f.x as usize) * 4;
        for dx in 0..f.w as usize {
            let sx = (dx * sw / f.w as usize).min(sw - 1);
            let s = (sy * sw + sx) * 3;
            let o = row + dx * 4;
            out[o] = frame.rgb[s + 2];
            out[o + 1] = frame.rgb[s + 1];
            out[o + 2] = frame.rgb[s];
        }
    }
    out
}

/// Draws a line of `colour` (red, green, blue), `thick` pixels wide, into a rendered area.
pub fn line(out: &mut [u8], area: (u32, u32), from: (f32, f32), to: (f32, f32), colour: [u8; 3]) {
    let (aw, ah) = (area.0 as i64, area.1 as i64);
    let steps = (to.0 - from.0)
        .abs()
        .max((to.1 - from.1).abs())
        .ceil()
        .max(1.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (cx, cy) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        for oy in -1..=1i64 {
            for ox in -1..=1i64 {
                let (x, y) = (cx.round() as i64 + ox, cy.round() as i64 + oy);
                if x >= 0 && y >= 0 && x < aw && y < ah {
                    let o = (y * aw + x) as usize * 4;
                    out[o] = colour[2];
                    out[o + 1] = colour[1];
                    out[o + 2] = colour[0];
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_needs_matching_data_and_goes_through_jpeg() {
        assert!(Frame::new(2, 2, vec![0; 11]).is_none());
        assert!(Frame::new(0, 2, vec![]).is_none());
        let f = Frame::new(16, 8, [200u8, 40, 40].repeat(16 * 8)).unwrap();
        let back = Frame::from_jpeg(&f.to_jpeg(90, false).unwrap()).unwrap();
        assert_eq!((back.w, back.h), (16, 8));
        let p = back.at(8, 4);
        assert!(p[0] > 170 && p[1] < 80, "red stays red: {p:?}");
        let gray = Frame::from_jpeg(&f.to_jpeg(90, true).unwrap()).unwrap();
        let g = gray.at(3, 3);
        assert!(g[0].abs_diff(g[1]) < 4 && g[1].abs_diff(g[2]) < 4);
        assert!(Frame::from_jpeg(b"no picture").is_none());
    }

    #[test]
    fn the_picture_is_centred_with_ground_around_it() {
        let f = fit((1920, 1080), (800, 800));
        assert_eq!((f.x, f.y, f.w, f.h), (0, 175, 800, 450));
        let frame = Frame::new(2, 1, vec![10, 20, 30, 10, 20, 30]).unwrap();
        let out = render(&frame, (4, 4), [1, 2, 3]);
        assert_eq!(&out[0..4], &[3, 2, 1, 255], "ground above");
        assert_eq!(&out[(4 + 1) * 4..(4 + 1) * 4 + 4], &[30, 20, 10, 255]);
    }

    #[test]
    fn a_line_stays_inside_the_area() {
        let mut out = vec![0u8; 8 * 8 * 4];
        line(&mut out, (8, 8), (-5.0, 3.0), (20.0, 3.0), [9, 8, 7]);
        assert_eq!(&out[(3 * 8 + 4) * 4..(3 * 8 + 4) * 4 + 3], &[7, 8, 9]);
        assert_eq!(out[0], 0);
    }
}
