//! A picture file as pixels. The file is hostile input: its size, the picture's size and the
//! memory the decoder may take are bounded before anything is decoded, and a damaged file
//! gives an error, never a panic. Decoders: the `image` crate (PNG, JPEG, GIF – the first
//! picture of an animation –, WebP, BMP, ICO). A camera's picture is turned upright by the
//! orientation its EXIF data names (JPEG, PNG `eXIf`, WebP); the file itself is not changed.

use crate::place::ReadError;
use std::io::{Cursor, Read};

/// Largest picture file read.
pub const MAX_FILE: u64 = 96 << 20;
/// Longest edge of a picture.
pub const MAX_EDGE: u32 = 16_384;
/// Most pixels of a picture (64 megapixels: 256 MiB as RGBA).
pub const MAX_PIXELS: u64 = 64_000_000;

/// A decoded picture: straight-alpha RGBA, rows top to bottom.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

impl Picture {
    /// A picture from its pixels; `None` when the sizes do not match.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Picture> {
        let len = u64::from(width) * u64::from(height) * 4;
        (width > 0 && height > 0 && rgba.len() as u64 == len).then_some(Picture {
            width,
            height,
            rgba,
        })
    }
}

/// Reads the whole file, refusing one larger than [`MAX_FILE`] (whatever its size says).
pub fn read_file(mut file: impl Read) -> Result<Vec<u8>, ReadError> {
    let mut bytes = Vec::new();
    let mut limited = (&mut file).take(MAX_FILE + 1);
    limited
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::Damaged)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

/// Decodes a picture file.
pub fn decode(bytes: &[u8]) -> Result<Picture, ReadError> {
    let reader = || {
        image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| ReadError::Damaged)
    };
    if reader()?.format().is_none() {
        return Err(ReadError::Unsupported);
    }
    // the size first: nothing is allocated for a picture that is too large
    let (width, height) = reader()?.into_dimensions().map_err(|e| error_of(&e))?;
    if width == 0 || height == 0 {
        return Err(ReadError::Damaged);
    }
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_EDGE || height > MAX_EDGE || pixels > MAX_PIXELS {
        return Err(ReadError::TooLarge);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_PIXELS * 4 * 2);
    let mut reader = reader()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| error_of(&e))?;
    // the way the camera was held (EXIF 0x0112); a file without it, or with a damaged one,
    // is shown as stored
    let orientation = image::ImageDecoder::orientation(&mut decoder)
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut decoded = image::DynamicImage::from_decoder(decoder).map_err(|e| error_of(&e))?;
    decoded.apply_orientation(orientation);
    let rgba = decoded.into_rgba8();
    let (width, height) = rgba.dimensions();
    Picture::new(width, height, rgba.into_raw()).ok_or(ReadError::Damaged)
}

fn error_of(e: &image::ImageError) -> ReadError {
    match e {
        image::ImageError::Unsupported(_) => ReadError::Unsupported,
        image::ImageError::Limits(_) => ReadError::TooLarge,
        _ => ReadError::Damaged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let px: Vec<u8> = (0..width * height)
            .flat_map(|i| [(i % 251) as u8, 40, 200, 255])
            .collect();
        image::RgbaImage::from_raw(width, height, px)
            .unwrap()
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn pictures_decode_to_rgba() {
        let p = decode(&png(7, 3)).unwrap();
        assert_eq!((p.width, p.height, p.rgba.len()), (7, 3, 84));
        assert_eq!(&p.rgba[4..8], &[1, 40, 200, 255]);
        for format in [image::ImageFormat::Jpeg, image::ImageFormat::Bmp] {
            let mut out = Vec::new();
            image::RgbImage::from_pixel(16, 8, image::Rgb([200, 30, 30]))
                .write_to(&mut Cursor::new(&mut out), format)
                .unwrap();
            let p = decode(&out).unwrap();
            assert_eq!((p.width, p.height), (16, 8), "{format:?}");
            assert!(p.rgba[0] > 150 && p.rgba[2] < 90, "{format:?}");
        }
    }

    /// A JPEG of 16×8, red at the left and blue at the right, with an EXIF block that names
    /// `orientation` (0: no EXIF block).
    fn jpeg_held(orientation: u16) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_fn(16, 8, |x, _| {
            if x < 8 {
                image::Rgb([220, 20, 20])
            } else {
                image::Rgb([20, 20, 220])
            }
        })
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
        .unwrap();
        if orientation == 0 {
            return out;
        }
        // APP1 "Exif": a big-endian TIFF header and one IFD with the orientation tag
        let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x0112u16.to_be_bytes());
        tiff.extend_from_slice(&3u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&orientation.to_be_bytes());
        tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut app1 = vec![0xFF, 0xE1];
        app1.extend_from_slice(&((2 + 6 + tiff.len()) as u16).to_be_bytes());
        app1.extend_from_slice(b"Exif\0\0");
        app1.extend_from_slice(&tiff);
        let mut held = out[..2].to_vec();
        held.extend_from_slice(&app1);
        held.extend_from_slice(&out[2..]);
        held
    }

    /// Whether the pixel at `x`, `y` is red (else blue).
    fn red(p: &Picture, x: u32, y: u32) -> bool {
        let at = ((y * p.width + x) * 4) as usize;
        p.rgba[at] > 150 && p.rgba[at + 2] < 90
    }

    #[test]
    fn a_camera_picture_is_turned_by_its_exif_orientation() {
        let plain = decode(&jpeg_held(0)).unwrap();
        assert_eq!((plain.width, plain.height), (16, 8));
        assert!(red(&plain, 1, 4) && !red(&plain, 14, 4));
        // 1: as stored
        let one = decode(&jpeg_held(1)).unwrap();
        assert_eq!((one.width, one.height), (16, 8));
        // 6: held turned, shown turned a quarter clockwise – the left (red) is now at the top
        let six = decode(&jpeg_held(6)).unwrap();
        assert_eq!((six.width, six.height), (8, 16));
        assert!(red(&six, 4, 1) && !red(&six, 4, 14));
        // 8: a quarter the other way – the red is at the bottom
        let eight = decode(&jpeg_held(8)).unwrap();
        assert_eq!((eight.width, eight.height), (8, 16));
        assert!(!red(&eight, 4, 1) && red(&eight, 4, 14));
        // 3: half a turn – the red is at the right
        let three = decode(&jpeg_held(3)).unwrap();
        assert_eq!((three.width, three.height), (16, 8));
        assert!(!red(&three, 1, 4) && red(&three, 14, 4));
        // a value outside 1..=8 is shown as stored
        let odd = decode(&jpeg_held(99)).unwrap();
        assert_eq!((odd.width, odd.height), (16, 8));
    }

    #[test]
    fn hostile_files_give_errors() {
        assert_eq!(decode(b"this is a text"), Err(ReadError::Unsupported));
        assert_eq!(decode(b""), Err(ReadError::Unsupported));
        let good = png(64, 64);
        // cut and damaged files: an error, never a panic
        for cut in [9, 20, 40, good.len() / 2, good.len() - 5] {
            assert!(decode(&good[..cut]).is_err(), "cut at {cut}");
        }
        let mut seed = 0x9e37_79b9_u32;
        for _ in 0..300 {
            let mut bad = good.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = seed as usize % bad.len();
                bad[at] ^= (seed >> 24) as u8 | 1;
            }
            let _ = decode(&bad);
        }
        // a header that claims a huge picture is refused before anything is allocated
        let mut huge = good.clone();
        huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        assert!(decode(&huge).is_err());
        assert_eq!(
            read_file(std::io::repeat(0).take(MAX_FILE + 10)),
            Err(ReadError::TooLarge)
        );
    }
}
