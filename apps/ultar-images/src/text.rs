//! Text in the picture ("scan text"): the picture goes to the device's text recognition
//! service (`ocr.read`, on the device, nothing is kept) and its lines come back with their
//! places. The service takes a JPEG of bounded size, so a large picture is sent smaller and
//! the places are scaled back. No input/output here but the encoder.

use crate::decode::Picture;
use ultar_bus::messages::ocr::{TextLine, MAX_PICTURE, MAX_SIDE};

/// Longest edge of the picture sent (text stays readable, the file stays small).
pub const SEND_EDGE: u32 = 2400;

/// Why the text could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// The service is not there (or the app may not call it).
    NoService,
    /// The device has no recognition models.
    NoModels,
    /// Other pictures are being read.
    Busy,
    /// The picture could not be sent or read.
    Failed,
}

impl TextError {
    /// The message key of the reason.
    pub fn key(self) -> &'static str {
        match self {
            TextError::NoService => "images.text.error.service",
            TextError::NoModels => "images.text.error.models",
            TextError::Busy => "images.text.error.busy",
            TextError::Failed => "images.text.error.failed",
        }
    }
}

/// Reads the text of a JPEG file (the bus call; a test's stand-in).
pub type Reader = dyn Fn(Vec<u8>) -> Result<Vec<TextLine>, TextError> + Send + Sync;

/// The picture as the JPEG the service takes, and how many picture pixels one pixel of it
/// stands for. Transparency becomes white (paper). `None`: it cannot be made small enough.
pub fn prepare(picture: &Picture) -> Option<(Vec<u8>, f32)> {
    let longest = picture.width.max(picture.height);
    let mut edge = longest.min(SEND_EDGE).min(MAX_SIDE);
    for _ in 0..6 {
        let per = longest as f32 / edge as f32;
        let (w, h) = (
            ((picture.width as f32 / per).round() as u32).clamp(1, MAX_SIDE),
            ((picture.height as f32 / per).round() as u32).clamp(1, MAX_SIDE),
        );
        let rgb = on_paper(picture, w, h);
        for quality in [85u8, 70, 55] {
            let mut out = Vec::new();
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
            if rgb.write_with_encoder(encoder).is_ok() && out.len() <= MAX_PICTURE {
                return Some((out, per));
            }
        }
        edge = (edge * 3 / 4).max(64);
    }
    None
}

/// The picture at `w` × `h` on white (the mean of the pixels each new pixel covers, up to
/// 3 × 3).
pub(crate) fn on_paper(picture: &Picture, w: u32, h: u32) -> image::RgbImage {
    let taps = (picture.width / w.max(1)).clamp(1, 3);
    image::RgbImage::from_fn(w, h, |x, y| {
        let (mut sum, mut n) = ([0u32; 3], 0u32);
        for j in 0..taps {
            for i in 0..taps {
                let sx = ((x * taps + i) as u64 * u64::from(picture.width) / u64::from(w * taps))
                    .min(u64::from(picture.width - 1)) as usize;
                let sy = ((y * taps + j) as u64 * u64::from(picture.height) / u64::from(h * taps))
                    .min(u64::from(picture.height - 1)) as usize;
                let at = (sy * picture.width as usize + sx) * 4;
                let a = u32::from(picture.rgba[at + 3]);
                for (c, total) in sum.iter_mut().enumerate() {
                    *total += (u32::from(picture.rgba[at + c]) * a + 255 * (255 - a)) / 255;
                }
                n += 1;
            }
        }
        image::Rgb([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8])
    })
}

/// The lines with their places in the picture's own pixels (`per` from [`prepare`]); lines
/// without text are dropped.
pub fn scaled(lines: Vec<TextLine>, per: f32) -> Vec<TextLine> {
    let up = |v: u32| (v as f32 * per).round() as u32;
    lines
        .into_iter()
        .filter(|l| !l.text.trim().is_empty())
        .map(|l| TextLine {
            x: up(l.x),
            y: up(l.y),
            w: up(l.w).max(1),
            h: up(l.h).max(1),
            ..l
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(width: u32, height: u32) -> Picture {
        let mut seed = 7u32;
        let rgba = (0..width * height)
            .flat_map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let v = (seed >> 24) as u8;
                [v, v.wrapping_mul(3), v.wrapping_add(90), 255]
            })
            .collect();
        Picture::new(width, height, rgba).unwrap()
    }

    #[test]
    fn a_small_picture_is_sent_as_it_is() {
        let pic = Picture::new(40, 20, [255u8, 255, 255, 255].repeat(800)).unwrap();
        let (jpeg, per) = prepare(&pic).unwrap();
        assert_eq!(per, 1.0);
        let back = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((back.width(), back.height()), (40, 20));
    }

    #[test]
    fn a_large_picture_is_sent_smaller_and_fits_the_service() {
        // noise compresses badly: the worst case for the size
        let pic = noise(5000, 3000);
        let (jpeg, per) = prepare(&pic).unwrap();
        assert!(jpeg.len() <= MAX_PICTURE, "{} bytes", jpeg.len());
        let back = image::load_from_memory(&jpeg).unwrap();
        assert!(back.width() <= SEND_EDGE && back.height() <= SEND_EDGE);
        assert!((per - 5000.0 / back.width() as f32).abs() < 0.01);
        // the places come back in the picture's own pixels
        let line = TextLine {
            text: "مرحبا".into(),
            x: 10,
            y: 20,
            w: 100,
            h: 30,
            sure: 90,
        };
        let empty = TextLine {
            text: "  ".into(),
            ..line.clone()
        };
        let lines = scaled(vec![line, empty], per);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].x, (10.0 * per).round() as u32);
        assert_eq!(lines[0].h, (30.0 * per).round() as u32);
    }

    #[test]
    fn transparency_becomes_paper() {
        let pic = Picture::new(8, 8, [0u8, 0, 0, 0].repeat(64)).unwrap();
        let (jpeg, _) = prepare(&pic).unwrap();
        let back = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert!(back.get_pixel(4, 4).0.iter().all(|c| *c > 240));
    }
}
