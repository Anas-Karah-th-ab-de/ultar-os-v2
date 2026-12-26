//! Pictures of a document: PNG and JPEG decoding to the pixel order of the canvas and a small
//! cache. Other picture formats (GIF, WMF) are kept in the file and saved again unchanged but
//! shown as a frame with their name.
//!
//! A document comes from anywhere, and so do its pictures: a process apart reads them
//! (`ultar-apart`). One that breaks its reader is a frame like the others; the window and what
//! was written stay.

use std::collections::HashMap;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;
use ultar_apart::{picture, Limits, Lost, Origin, Warm};

/// Most pixels a picture may have (guards memory).
const MAX_PIXELS: u64 = 40_000_000;
/// Widest a photo is kept for the screen; the file keeps it whole.
const MAX_SHOWN: usize = 2400;
/// Largest picture file that is read.
const MAX_FILE: usize = 64 << 20;
/// Longest work on one picture: the window waits for it.
const MOST: Duration = Duration::from_secs(10);
/// Address space of the helper: the file, the largest picture twice, and the program.
const SPACE: u64 = 512 << 20;

/// The program's helpers that read pictures.
pub static HELPER: Origin = Origin::new("--read-picture");

/// The helper: what the program does when it was started as one. A question is a picture file.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: MAX_FILE,
        space: SPACE,
        time: MOST * 2,
    };
    ultar_apart::serve(&limits, |file| {
        picture::put(decode(file).map(|d| (d.w, d.h, d.xrgb)))
    })
}

/// Reads the pictures of a document, one after the other.
#[derive(Debug)]
pub struct Reader {
    helper: Warm,
    /// What the next one may take. After one that takes longer it is half of that: a document full
    /// of them holds the window no longer than two.
    most: Duration,
}

impl Default for Reader {
    fn default() -> Reader {
        Reader {
            helper: HELPER.warm(),
            most: MOST,
        }
    }
}

impl Reader {
    /// The picture in `file`; `Ok(None)`: it cannot be shown. An error: it ended its reader, and
    /// nobody should be given it to read.
    pub fn read(&mut self, file: &[u8]) -> Result<Option<Decoded>, Lost> {
        if file.len() > MAX_FILE {
            return Ok(None);
        }
        let most = picture::longest(MAX_PIXELS as usize, 4);
        match self.helper.ask(file, most, self.most, &|| false) {
            Ok(answer) => {
                let read = picture::take(answer, 4);
                Ok(read.map(|(w, h, xrgb)| Decoded { w, h, xrgb }))
            }
            // (a system that starts no second process shows the pictures all the same)
            Err(Lost::Start) => Ok(decode(file)),
            Err(lost) => {
                if lost == Lost::Slow {
                    self.most /= 2;
                }
                Err(lost)
            }
        }
    }
}

/// A decoded picture: BGRX pixels over a white ground.
pub struct Decoded {
    pub w: u32,
    pub h: u32,
    pub xrgb: Vec<u8>,
}

/// `true` for the signature of a JPEG file.
pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Width and height of a JPEG file in pixels (from its frame header).
pub fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    if !is_jpeg(b) {
        return None;
    }
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
            let h = u32::from(u16::from_be_bytes([b[i + 5], b[i + 6]]));
            let w = u32::from(u16::from_be_bytes([b[i + 7], b[i + 8]]));
            return (w > 0 && h > 0).then_some((w, h));
        }
        i += 2 + usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]]));
    }
    None
}

/// Whether `bytes` start like a PNG file.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

/// The size of a PNG in pixels, read from its header (without decoding).
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !is_png(bytes) || bytes.len() < 24 {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let (w, h) = (be(16), be(20));
    (w > 0 && h > 0).then_some((w, h))
}

/// Decodes a PNG into BGRX; transparency is blended over white (the paper).
pub fn decode_png(bytes: &[u8]) -> Option<Decoded> {
    let (w, h) = png_size(bytes)?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return None,
    };
    let mut xrgb = Vec::with_capacity(w as usize * h as usize * 4);
    for px in data.chunks_exact(channels) {
        let (r, g, b, a) = match channels {
            1 => (px[0], px[0], px[0], 255),
            2 => (px[0], px[0], px[0], px[1]),
            3 => (px[0], px[1], px[2], 255),
            _ => (px[0], px[1], px[2], px[3]),
        };
        let over = |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        xrgb.extend_from_slice(&[over(b), over(g), over(r), 255]);
    }
    (xrgb.len() == w as usize * h as usize * 4).then_some(Decoded {
        w: info.width,
        h: info.height,
        xrgb,
    })
}

/// Decodes a JPEG into BGRX, every nth pixel of one wider than [`MAX_SHOWN`].
pub fn decode_jpeg(bytes: &[u8]) -> Option<Decoded> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options};
    let (w, h) = jpeg_size(bytes)?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    let options = options::DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let rgb = d.decode().ok()?;
    let (w, h) = d.dimensions()?;
    if w == 0 || h == 0 || rgb.len() != w * h * 3 {
        return None;
    }
    let step = w.div_ceil(MAX_SHOWN);
    let (out_w, out_h) = ((w / step).max(1), (h / step).max(1));
    let mut xrgb = Vec::with_capacity(out_w * out_h * 4);
    for y in 0..out_h {
        for x in 0..out_w {
            let p = rgb.get((y * step * w + x * step) * 3..)?;
            xrgb.extend_from_slice(&[*p.get(2)?, *p.get(1)?, *p.first()?, 255]);
        }
    }
    Some(Decoded {
        w: u32::try_from(out_w).ok()?,
        h: u32::try_from(out_h).ok()?,
        xrgb,
    })
}

/// A picture the window can show.
fn decode(bytes: &[u8]) -> Option<Decoded> {
    if is_jpeg(bytes) {
        decode_jpeg(bytes)
    } else {
        decode_png(bytes)
    }
}

/// Decoded pictures by the identity of their bytes (address and length: the bytes live in
/// the document and do not move while it is open).
#[derive(Default)]
pub struct PictureCache {
    map: HashMap<(usize, usize), Option<Rc<Decoded>>>,
    reader: Reader,
}

impl PictureCache {
    pub fn get(&mut self, bytes: &[u8]) -> Option<Rc<Decoded>> {
        let key = (bytes.as_ptr() as usize, bytes.len());
        if self.map.len() > 64 {
            self.map.clear();
        }
        let reader = &mut self.reader;
        let read = || reader.read(bytes).ok().flatten().map(Rc::new);
        self.map.entry(key).or_insert_with(read).clone()
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// A 2 x 1 PNG: one opaque red and one fully transparent pixel.
    fn tiny() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 2, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().expect("header");
            w.write_image_data(&[255, 0, 0, 255, 0, 0, 0, 0])
                .expect("data");
        }
        out
    }

    #[test]
    fn png_size_and_pixels_over_white() {
        let bytes = tiny();
        assert_eq!(png_size(&bytes), Some((2, 1)));
        let d = decode_png(&bytes).expect("decodes");
        assert_eq!(&d.xrgb[0..4], &[0, 0, 255, 255], "opaque red as BGRX");
        assert_eq!(
            &d.xrgb[4..8],
            &[255, 255, 255, 255],
            "transparent becomes paper"
        );
        assert!(decode_png(b"not a png").is_none());
        assert!(PictureCache::default().get(&bytes).is_some());
    }

    #[test]
    fn a_photo_is_shown_and_a_wide_one_smaller() {
        for (w, h, shown) in [(40u16, 20u16, (40, 20)), (5000, 10, (1666, 3))] {
            let red = [200u8, 30, 20].repeat(usize::from(w) * usize::from(h));
            let mut jpeg = Vec::new();
            jpeg_encoder::Encoder::new(&mut jpeg, 95)
                .encode(&red, w, h, jpeg_encoder::ColorType::Rgb)
                .expect("encodes");
            let d = PictureCache::default().get(&jpeg).expect("decodes");
            assert_eq!((d.w, d.h), shown);
            let p = &d.xrgb[..4];
            let near = |a: u8, b: u8| a.abs_diff(b) < 8;
            assert!(near(p[0], 20) && near(p[1], 30) && near(p[2], 200), "{p:?}");
            // cut in the middle: a frame or what is there, never a panic
            let _ = decode_jpeg(&jpeg[..jpeg.len() / 2]);
            assert!(decode_jpeg(&jpeg[..30]).is_none());
        }
    }
}
