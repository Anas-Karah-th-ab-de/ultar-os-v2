//! A picture file as pixels. The file is hostile input: its size, the picture's size and the
//! memory the decoder may take are bounded before anything is decoded, and a damaged file
//! gives an error, never a panic. Decoders: the `image` crate (PNG, JPEG, GIF, WebP, BMP, ICO,
//! TIFF – its first page), drawings (SVG) in [`crate::svg`];
//! the pictures of an animation (GIF, WebP, animated PNG) come from [`film`]. A camera's
//! picture is turned upright by the orientation its EXIF data names (JPEG, PNG `eXIf`, WebP);
//! the file itself is not changed.

use crate::place::ReadError;
use image::DynamicImage;
use std::borrow::Cow;
use std::io::{self, Cursor, Read, Write};
use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;
use ultar_apart::{Kept, Room};

/// Largest picture file read.
pub const MAX_FILE: u64 = 96 << 20;
/// Longest edge of a picture.
pub const MAX_EDGE: u32 = 16_384;
/// Most pixels of a picture (64 megapixels: 256 MiB as RGBA).
pub const MAX_PIXELS: u64 = 64_000_000;

/// Where pixels lie.
enum Pixels {
    /// They were made here.
    Own(Vec<u8>),
    /// The helper that read the file wrote them ([`crate::reader`]).
    Kept(Kept),
}

impl Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Pixels::Own(bytes) => bytes,
            Pixels::Kept(bytes) => bytes,
        }
    }
}

/// A decoded picture: straight-alpha RGBA, rows top to bottom. A part cut out of it
/// ([`Picture::part`]) shares its pixels: cutting costs no memory, also with a large picture.
#[derive(Clone)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    pixels: Arc<Pixels>,
    /// The byte its first pixel starts at, and the bytes from one row to the next.
    first: usize,
    across: usize,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Picture) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.rows().eq(other.rows())
    }
}

impl Eq for Picture {}

impl Picture {
    /// A picture from its pixels; `None` when the sizes do not match.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Picture> {
        let len = u64::from(width) * u64::from(height) * 4;
        (width > 0 && height > 0 && rgba.len() as u64 == len).then_some(Picture {
            width,
            height,
            pixels: Arc::new(Pixels::Own(rgba)),
            first: 0,
            across: width as usize * 4,
        })
    }

    /// The pictures of these widths and heights that a helper wrote into `room`, one after the
    /// other; `None`: there cannot be such pictures, or not so many.
    pub(crate) fn kept(sizes: &[(u32, u32)], room: Room) -> Option<Vec<Picture>> {
        let mut firsts = Vec::new();
        let mut all = 0usize;
        for (width, height) in sizes {
            let edges = 1..=MAX_EDGE;
            if !edges.contains(width) || !edges.contains(height) {
                return None;
            }
            firsts.push(all);
            let long = u64::from(*width) * u64::from(*height) * 4;
            all = all.checked_add(usize::try_from(long).ok()?)?;
        }
        let pixels = Arc::new(Pixels::Kept(room.keep(all).ok()?));
        let picture = |((width, height), first): (&(u32, u32), usize)| Picture {
            width: *width,
            height: *height,
            pixels: pixels.clone(),
            first,
            across: *width as usize * 4,
        };
        Some(sizes.iter().zip(firsts).map(picture).collect())
    }

    /// The pixel `x`, `y` (inside the picture): red, green, blue, opacity.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = self.first + y as usize * self.across + x as usize * 4;
        let p = &self.pixels[at..at + 4];
        [p[0], p[1], p[2], p[3]]
    }

    /// Its rows, top to bottom.
    pub fn rows(&self) -> impl Iterator<Item = &[u8]> {
        let long = self.width as usize * 4;
        let start = |y: u32| self.first + y as usize * self.across;
        (0..self.height).map(move |y| &self.pixels[start(y)..start(y) + long])
    }

    /// All its pixels, one row after the other.
    pub fn rgba(&self) -> Cow<'_, [u8]> {
        if self.across == self.width as usize * 4 {
            let long = self.across * self.height as usize;
            return Cow::Borrowed(&self.pixels[self.first..self.first + long]);
        }
        Cow::Owned(self.rows().flatten().copied().collect())
    }

    /// The part of `width` × `height` pixels at `x`, `y`; `None` when it is not inside.
    pub fn part(&self, x: u32, y: u32, width: u32, height: u32) -> Option<Picture> {
        let within = |from: u32, long: u32, most: u32| {
            long > 0 && from.checked_add(long).is_some_and(|end| end <= most)
        };
        let inside = within(x, width, self.width) && within(y, height, self.height);
        inside.then(|| Picture {
            width,
            height,
            pixels: self.pixels.clone(),
            first: self.first + y as usize * self.across + x as usize * 4,
            across: self.across,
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
    let mut rgba = Vec::new();
    let (width, height) = write_rgba(bytes, &mut rgba)?;
    Picture::new(width, height, rgba).ok_or(ReadError::Damaged)
}

/// Rows of a picture made and written at once.
const ROWS: u32 = 64;

/// The pixels of `image` as RGBA, some rows at a time: a large picture is never there twice.
fn write_rows(image: &DynamicImage, out: &mut impl Write) -> io::Result<()> {
    let (width, height) = (image.width(), image.height());
    match image {
        DynamicImage::ImageRgba8(pixels) => out.write_all(pixels.as_raw()),
        DynamicImage::ImageRgb8(pixels) => {
            let some = width as usize * ROWS as usize;
            let mut rows = vec![255; some * 4];
            for from in pixels.as_raw().chunks(some * 3) {
                for (to, rgb) in rows.chunks_exact_mut(4).zip(from.chunks_exact(3)) {
                    to[..3].copy_from_slice(rgb);
                }
                out.write_all(&rows[..from.len() / 3 * 4])?;
            }
            Ok(())
        }
        // (greys, 16 bits for each colour)
        _ => (0..height).step_by(ROWS as usize).try_for_each(|y| {
            let rows = image.crop_imm(0, y, width, ROWS.min(height - y));
            out.write_all(rows.into_rgba8().as_raw())
        }),
    }
}

/// Decodes a picture file and writes its pixels to `out` (RGBA, row by row); its size.
pub(crate) fn write_rgba(bytes: &[u8], out: &mut impl Write) -> Result<(u32, u32), ReadError> {
    let reader = || {
        image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| ReadError::Damaged)
    };
    if reader()?.format().is_none() {
        if crate::svg::is_drawing(bytes) {
            let drawing = crate::svg::decode(bytes)?;
            let written = out.write_all(&drawing.rgba());
            written.map_err(|_| ReadError::TooLarge)?;
            return Ok((drawing.width, drawing.height));
        }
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
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(|e| error_of(&e))?;
    decoded.apply_orientation(orientation);
    write_rows(&decoded, out).map_err(|_| ReadError::TooLarge)?;
    Ok((decoded.width(), decoded.height()))
}

/// Most bytes the pictures of an animation take together (as RGBA); a larger one stands still.
pub const MAX_FILM: u64 = 128 << 20;
/// Most pictures of an animation.
pub const MAX_FRAMES: usize = 2000;
/// Shortest time a picture of an animation is shown (as the browsers do: a file that names
/// none, or less than two hundredths, means a tenth of a second).
const MIN_DELAY: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

/// The pictures of an animation and how often it plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Film {
    /// The pictures, each with the time it is shown.
    pub frames: Vec<(Arc<Picture>, Duration)>,
    /// Plays so many times (`None`: on and on).
    pub times: Option<u32>,
}

/// How long a picture that names `delay` is shown.
fn shown_for(delay: image::Delay) -> Duration {
    let delay = Duration::from(delay);
    if delay < MIN_DELAY {
        DEFAULT_DELAY
    } else {
        delay
    }
}

/// The animation in a file; `None`: a still picture, a damaged one, or one larger than
/// [`MAX_FILM`] or [`MAX_FRAMES`] (its first picture is shown then).
pub fn film(bytes: &[u8]) -> Option<Film> {
    use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
    use image::{AnimationDecoder, ImageDecoder, ImageFormat};
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_FILM);
    let input = Cursor::new(bytes);
    let (frames, count) = match image::guess_format(bytes).ok()? {
        ImageFormat::Gif => {
            let mut d = GifDecoder::new(input).ok()?;
            d.set_limits(limits).ok()?;
            let count = d.loop_count();
            (d.into_frames(), count)
        }
        ImageFormat::WebP => {
            let mut d = WebPDecoder::new(input).ok()?;
            d.set_limits(limits).ok()?;
            if !d.has_animation() {
                return None;
            }
            let count = d.loop_count();
            (d.into_frames(), count)
        }
        ImageFormat::Png => {
            let d = PngDecoder::with_limits(input, limits).ok()?;
            if !d.is_apng().ok()? {
                return None;
            }
            let d = d.apng().ok()?;
            let count = d.loop_count();
            (d.into_frames(), count)
        }
        _ => return None,
    };
    let mut out = Vec::new();
    let mut size = 0;
    for frame in frames {
        // a file cut in the middle plays what is there
        let Ok(frame) = frame else { break };
        let delay = shown_for(frame.delay());
        let rgba = frame.into_buffer();
        let (width, height) = rgba.dimensions();
        let picture = Picture::new(width, height, rgba.into_raw())?;
        size += u64::from(width) * u64::from(height) * 4;
        if size > MAX_FILM || out.len() >= MAX_FRAMES {
            return None;
        }
        out.push((Arc::new(picture), delay));
    }
    let times = match count {
        image::metadata::LoopCount::Infinite => None,
        image::metadata::LoopCount::Finite(n) => Some(n.get()),
    };
    (out.len() > 1).then_some(Film { frames: out, times })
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
        assert_eq!((p.width, p.height, p.rgba().len()), (7, 3, 84));
        assert_eq!(p.pixel(1, 0), [1, 40, 200, 255]);
        for format in [
            image::ImageFormat::Jpeg,
            image::ImageFormat::Bmp,
            image::ImageFormat::Tiff,
        ] {
            let mut out = Vec::new();
            image::RgbImage::from_pixel(16, 8, image::Rgb([200, 30, 30]))
                .write_to(&mut Cursor::new(&mut out), format)
                .unwrap();
            let p = decode(&out).unwrap();
            assert_eq!((p.width, p.height), (16, 8), "{format:?}");
            let first = p.pixel(0, 0);
            assert!(first[0] > 150 && first[2] < 90, "{format:?}");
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
        let p = p.pixel(x, y);
        p[0] > 150 && p[2] < 90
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
    fn damaged_tiff_files_give_errors() {
        let mut good = Vec::new();
        image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 90]))
            .write_to(&mut Cursor::new(&mut good), image::ImageFormat::Tiff)
            .unwrap();
        assert!(decode(&good).is_ok());
        for cut in (0..good.len()).step_by(61) {
            assert!(decode(&good[..cut]).is_err(), "cut at {cut}");
        }
        // the header and the directory behind the pixels are where a file lies
        let (mut seed, len) = (0x2545_f491_u32, good.len());
        for round in 0..600 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let place = (seed >> 8) as usize;
                let at = match round % 3 {
                    0 => place % 8,
                    _ => len - 1 - place % (len - 3600).max(1),
                };
                bad[at] = (seed >> 24) as u8;
            }
            if let Ok(p) = decode(&bad) {
                assert!(u64::from(p.width) * u64::from(p.height) <= MAX_PIXELS);
            }
        }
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

    fn gif(frames: u8, repeat: image::codecs::gif::Repeat) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = image::codecs::gif::GifEncoder::new(&mut out);
        e.set_repeat(repeat).unwrap();
        for i in 0..frames {
            let px = image::RgbaImage::from_pixel(8, 4, image::Rgba([i * 40, 0, 0, 255]));
            let delay = image::Delay::from_numer_denom_ms(u32::from(i) * 50, 1);
            e.encode_frame(image::Frame::from_parts(px, 0, 0, delay))
                .unwrap();
        }
        drop(e);
        out
    }

    #[test]
    fn an_animation_gives_its_pictures_with_their_times() {
        use image::codecs::gif::Repeat;
        let f = film(&gif(3, Repeat::Infinite)).unwrap();
        let times: Vec<_> = f.frames.iter().map(|f| f.1.as_millis()).collect();
        assert_eq!(times, [100, 50, 100], "no time named: a tenth of a second");
        assert_eq!(f.times, None);
        assert!(f.frames[2].0.pixel(0, 0)[0] > f.frames[1].0.pixel(0, 0)[0]);
        assert_eq!(film(&gif(2, Repeat::Finite(3))).unwrap().times, Some(3));
        // still pictures are no film; a damaged one neither
        assert_eq!(film(&gif(1, Repeat::Infinite)), None);
        assert_eq!(film(&png(4, 4)), None);
        assert_eq!(film(b"GIF89a"), None);
        let whole = gif(5, Repeat::Infinite);
        for cut in 0..whole.len() {
            if let Some(f) = film(&whole[..cut]) {
                assert!(f.frames.len() <= 5);
            }
        }
    }
}
