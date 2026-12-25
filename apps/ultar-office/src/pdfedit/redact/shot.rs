//! The picture that takes the place of a blacked page.

use crate::pdf::PdfDoc;

/// How fine it is.
pub(super) const DPI: u32 = 200;
/// Packed without loss it may take this many bytes; a larger one (a photo, a scan) becomes a JPEG.
const PLAIN: usize = 1_500_000;
/// ... of this quality.
const QUALITY: u8 = 90;
/// A part of the picture shows something when its brightness changes by more than this.
const SEEN: u8 = 24;
/// Black, with what drawing a picture smaller does to it.
const BLACK: u8 = 40;

/// A page drawn: its pixels (sRGB) and how many of them a point is.
pub(super) struct Shot {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    scale: (f32, f32),
    /// Height of the page in points (pixels count from the top, points from the bottom).
    high: f32,
}

impl Shot {
    pub fn of(doc: &PdfDoc, page: usize, dpi: u32) -> Option<Shot> {
        let (w, h, rgb) = doc.render_print(page, dpi, true)?;
        let (pw, ph) = doc.page_size(page);
        Some(Shot {
            w: w as usize,
            h: h as usize,
            rgb,
            scale: (w as f32 / pw.max(1.0), h as f32 / ph.max(1.0)),
            high: ph,
        })
    }

    /// The pixels a box (x0, y0, x1, y1 in points) touches, or – with `inside` – those that lie
    /// whole in it, a pixel from its edges: columns and rows.
    fn pixels(&self, r: &[f32; 4], inside: bool) -> [std::ops::Range<usize>; 2] {
        let span = |from: f32, to: f32, most: usize| {
            let (a, b) = match inside {
                true => (from.ceil() + 1.0, to.floor() - 1.0),
                false => (from.floor(), to.ceil()),
            };
            let at = |v: f32| (v.max(0.0) as usize).min(most);
            at(a)..at(b).max(at(a))
        };
        let (sx, sy) = self.scale;
        [
            span(r[0] * sx, r[2] * sx, self.w),
            span((self.high - r[3]) * sy, (self.high - r[1]) * sy, self.h),
        ]
    }

    /// Paints a box black.
    pub fn blacken(&mut self, r: &[f32; 4]) {
        let [columns, rows] = self.pixels(r, false);
        for y in rows {
            let row = y * self.w;
            self.rgb[(row + columns.start) * 3..(row + columns.end) * 3].fill(0);
        }
    }

    /// The brightness of the pixels inside a box, one after the other.
    fn light(&self, r: &[f32; 4]) -> impl Iterator<Item = u8> + '_ {
        let [columns, rows] = self.pixels(r, true);
        let place = move |y: usize| columns.clone().map(move |x| (y * self.w + x) * 3);
        rows.flat_map(place).map(|at| {
            let [r, g, b] = [at, at + 1, at + 2].map(|i| u32::from(self.rgb[i]));
            ((r * 299 + g * 587 + b * 114) / 1000) as u8
        })
    }

    /// Whether a box is black (its edges may share a pixel with the page beside it).
    pub fn black(&self, r: &[f32; 4]) -> bool {
        self.light(r).all(|v| v < BLACK)
    }

    /// Whether anything can be seen in a box: inside its edges it is not all of one brightness.
    pub fn shows(&self, r: &[f32; 4]) -> bool {
        let ends = |(low, high): (u8, u8), v: u8| (low.min(v), high.max(v));
        let (low, high) = self.light(r).fold((u8::MAX, 0), ends);
        high.saturating_sub(low) > SEEN
    }

    /// The picture as an image object: the entries of its dictionary and its data.
    pub fn packed(self) -> Option<(String, Vec<u8>)> {
        let (w, h) = (self.w, self.h);
        let grey = self
            .rgb
            .chunks_exact(3)
            .all(|p| p[0] == p[1] && p[1] == p[2]);
        let (pixels, colours, space) = match grey {
            true => (
                self.rgb.iter().copied().step_by(3).collect(),
                1,
                "DeviceGray",
            ),
            false => (self.rgb, 3, "DeviceRGB"),
        };
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /{space} \
             /BitsPerComponent 8"
        );
        let plain = differences(&pixels, w * colours);
        if plain.len() <= PLAIN {
            let how = format!(
                "{dict} /Filter /FlateDecode /DecodeParms << /Predictor 12 /Colors {colours} \
                 /BitsPerComponent 8 /Columns {w} >>"
            );
            return Some((how, plain));
        }
        let kind = match grey {
            true => jpeg_encoder::ColorType::Luma,
            false => jpeg_encoder::ColorType::Rgb,
        };
        let mut file = Vec::new();
        let encoder = jpeg_encoder::Encoder::new(&mut file, QUALITY);
        let (w, h) = (u16::try_from(w).ok()?, u16::try_from(h).ok()?);
        encoder.encode(&pixels, w, h, kind).ok()?;
        Some((format!("{dict} /Filter /DCTDecode"), file))
    }
}

/// Pixels packed without loss: every row as its difference to the one above it (PNG, "up").
fn differences(pixels: &[u8], row: usize) -> Vec<u8> {
    let row = row.max(1);
    let mut rows = Vec::with_capacity(pixels.len() + pixels.len() / row + 1);
    let mut above = vec![0u8; row];
    for line in pixels.chunks_exact(row) {
        rows.push(2);
        rows.extend(line.iter().zip(&above).map(|(v, u)| v.wrapping_sub(*u)));
        above.copy_from_slice(line);
    }
    miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6)
}
