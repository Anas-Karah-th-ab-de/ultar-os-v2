//! The pictures of a video call (`call.picture`): JPEGs from the call service, the other side's as
//! the network brought them. A process apart reads them (`ultar-apart`): one that breaks the
//! decoder costs that picture, the window and the call go on.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::process::ExitCode;
use std::time::Duration;
use ultar_apart::{picture, Limits, Lost, Origin, Warm};
use ultar_bus::messages::call::MAX_PICTURE;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::geom::PixelRect;

/// Largest picture shown (a call sends 320×240; more is a broken or hostile sender).
pub const MAX_SIDE: usize = 1280;
/// Longest work on one picture: the window waits for it.
const MOST: Duration = Duration::from_millis(500);
/// Address space of the helper.
const SPACE: u64 = 256 << 20;

/// The program's helpers that read pictures.
pub static HELPER: Origin = Origin::new("--read-picture");

/// A picture in BGRX, one row after the other: its width, its height, its pixels.
type Rows = (u32, u32, Vec<u8>);

/// The helper: what the program does when it was started as one. A question is the width and the
/// height to fit into (0: as large as it is) and the picture.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: 8 + MAX_PICTURE,
        space: SPACE,
        time: MOST * 10,
    };
    ultar_apart::serve(&limits, |question| picture::put(answer(question)))
}

fn answer(question: &[u8]) -> Option<Rows> {
    let (width, rest) = question.split_first_chunk()?;
    let (height, jpeg) = rest.split_first_chunk()?;
    let fit = (u32::from_le_bytes(*width), u32::from_le_bytes(*height));
    rows(jpeg, (fit != (0, 0)).then_some(fit))
}

/// Reads the pictures of a call, one after the other.
#[derive(Debug)]
pub struct Reader(Warm);

impl Default for Reader {
    fn default() -> Reader {
        Reader(HELPER.warm())
    }
}

impl Reader {
    /// The picture in `jpeg`, made smaller to fit into `fit` (width, height) when given
    /// (`None`: not a JPEG, too large, or one that breaks its reader).
    pub fn canvas(&mut self, jpeg: &[u8], fit: Option<(u32, u32)>) -> Option<Canvas> {
        if jpeg.len() > MAX_PICTURE {
            return None;
        }
        let (width, height) = fit.unwrap_or_default();
        let question = [&width.to_le_bytes()[..], &height.to_le_bytes(), jpeg].concat();
        let most = picture::longest(MAX_SIDE * MAX_SIDE, 4);
        let read = match self.0.ask(&question, most, MOST, &|| false) {
            Ok(answer) => picture::take(answer, 4),
            // (a system that starts no second process shows the pictures all the same)
            Err(Lost::Start) => rows(jpeg, fit),
            Err(_) => None,
        };
        canvas(read?)
    }
}

/// Decodes `jpeg`.
fn rows(jpeg: &[u8], fit: Option<(u32, u32)>) -> Option<Rows> {
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .set_max_width(MAX_SIDE)
        .set_max_height(MAX_SIDE)
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(
        zune_jpeg::zune_core::bytestream::ZCursor::new(jpeg),
        options,
    );
    let rgb = d.decode().ok()?;
    let (sw, sh) = d.dimensions()?;
    if sw == 0 || sh == 0 || rgb.len() != sw * sh * 3 {
        return None;
    }
    let (w, h) = match fit.map(|(w, h)| (w as usize, h as usize)) {
        // the whole picture in the box, sides in the picture's ratio
        Some((bw, bh)) if sw > bw || sh > bh => {
            let s = (bw as f64 / sw as f64).min(bh as f64 / sh as f64);
            (
                ((sw as f64 * s) as usize).max(1),
                ((sh as f64 * s) as usize).max(1),
            )
        }
        _ => (sw, sh),
    };
    let mut rows = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = (y * sh / h) * sw;
        for x in 0..w {
            let p = &rgb[(row + x * sw / w) * 3..][..3];
            rows.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?, rows))
}

/// What was read as the content of a picture node.
fn canvas((w, h, rows): Rows) -> Option<Canvas> {
    let mut c = Canvas::new(w, h, PixelFormat::Bgrx8).ok()?;
    let area = PixelRect::new(0, 0, i32::try_from(w).ok()?, i32::try_from(h).ok()?);
    c.write_bgrx(area, &rows, w as usize * 4).ok()?;
    c.take_damage();
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16×8 JPEG: red left half, blue right half.
    fn sample() -> Vec<u8> {
        let mut rgb = Vec::new();
        for _ in 0..8 {
            for x in 0..16 {
                rgb.extend_from_slice(if x < 8 {
                    &[220, 20, 20]
                } else {
                    &[20, 20, 220]
                });
            }
        }
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 90)
            .encode(&rgb, 16, 8, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        out
    }

    #[test]
    fn a_jpeg_becomes_a_canvas_of_its_size() {
        let canvas = |jpeg: &[u8], fit| Reader::default().canvas(jpeg, fit);
        let c = canvas(&sample(), None).unwrap();
        assert_eq!((c.width(), c.height()), (16, 8));
        assert!(canvas(b"no picture", None).is_none());
        assert!(canvas(&[], None).is_none());
        // made smaller to fit, in its ratio
        let c = canvas(&sample(), Some((8, 8))).unwrap();
        assert_eq!((c.width(), c.height()), (8, 4));
        let c = canvas(&sample(), Some((64, 64))).unwrap();
        assert_eq!((c.width(), c.height()), (16, 8));
    }
}
