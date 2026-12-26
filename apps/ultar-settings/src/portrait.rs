//! A user's own picture for the account service: the bytes of the file the person chose in
//! Files are hostile input. Only PNG and JPEG are taken, decoded under hard limits (edge,
//! pixels, decoder memory), cut to the middle square, shrunk with a box filter to [`EDGE`]
//! and sent as a PNG that fits [`MAX_PICTURE_BYTES`] – whatever the photo was, the account
//! service gets a small picture it accepts. A damaged file gives a reason, never a panic. All of
//! it happens in a process apart ([`read`]): a file that breaks its reader is a damaged one, and
//! Settings stays as it is.

use std::process::ExitCode;
use std::time::Duration;
use ultar_apart::{Limits, Lost, Origin};
use ultar_bus::messages::account_local::MAX_PICTURE_BYTES;

/// Largest file that is read.
pub const MAX_FILE: u64 = 16 * 1024 * 1024;
/// Longest edge of a picture that is decoded.
pub const MAX_EDGE: u32 = 8192;
/// Most pixels of a picture that is decoded.
pub const MAX_PIXELS: u64 = 24_000_000;
/// Edge of the picture sent (square; 192 × 192 RGBA stays below the service's limit).
pub const EDGE: u32 = 192;
/// Longest work on one picture: the window waits for it.
const MOST: Duration = Duration::from_secs(10);
/// Address space of the helper: the largest file, its pixels twice, the program.
const SPACE: u64 = 512 << 20;

/// The program's helpers that make a user's picture.
pub static HELPER: Origin = Origin::new("--read-picture");

/// The helper: what the program does when it was started as one. A question is a file; its answer
/// begins with 0 and is the picture to send, or is one of the reasons why there is none.
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: MAX_FILE as usize,
        space: SPACE,
        time: MOST * 2,
    };
    ultar_apart::serve(&limits, |file| match prepare(file) {
        Ok(png) => [&[0], &png[..]].concat(),
        Err(PortraitError::Unsupported) => vec![1],
        Err(PortraitError::TooLarge) => vec![2],
        Err(PortraitError::Damaged) => vec![3],
    })
}

/// As [`prepare`], in a process apart.
pub fn read(bytes: &[u8]) -> Result<Vec<u8>, PortraitError> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(PortraitError::TooLarge);
    }
    let most = 1 + MAX_PICTURE_BYTES;
    let answer = match HELPER.warm().ask(bytes, most, MOST, &|| false) {
        Ok(answer) => answer,
        // (a system that starts no second process takes the picture all the same)
        Err(Lost::Start) => return prepare(bytes),
        Err(_) => return Err(PortraitError::Damaged),
    };
    match answer.split_first() {
        Some((0, png)) => Ok(png.to_vec()),
        Some((1, _)) => Err(PortraitError::Unsupported),
        Some((2, _)) => Err(PortraitError::TooLarge),
        _ => Err(PortraitError::Damaged),
    }
}

/// Why a file cannot be a user's picture (the key of the text shown at the row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortraitError {
    /// Not a PNG or JPEG file.
    Unsupported,
    /// Larger than the limits.
    TooLarge,
    /// The decoder refused the data.
    Damaged,
}

impl PortraitError {
    /// The message key.
    pub fn key(self) -> &'static str {
        match self {
            PortraitError::Unsupported => "app.settings.users.picture.unsupported",
            PortraitError::TooLarge => "app.settings.users.picture.too_large",
            PortraitError::Damaged => "app.settings.users.picture.damaged",
        }
    }
}

/// Straight-alpha RGBA pixels, rows top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// The picture to send for the file `bytes`: a PNG of [`EDGE`] × [`EDGE`] (smaller pictures
/// keep their size, cut square).
pub fn prepare(bytes: &[u8]) -> Result<Vec<u8>, PortraitError> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(PortraitError::TooLarge);
    }
    let full = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        decode_png(bytes)?
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        decode_jpeg(bytes)?
    } else {
        return Err(PortraitError::Unsupported);
    };
    let small = shrink(&square(&full), EDGE);
    let png = encode(&small).ok_or(PortraitError::Damaged)?;
    (png.len() <= MAX_PICTURE_BYTES)
        .then_some(png)
        .ok_or(PortraitError::TooLarge)
}

fn check_size(w: u64, h: u64) -> Result<(), PortraitError> {
    if w == 0 || h == 0 {
        return Err(PortraitError::Damaged);
    }
    if w > u64::from(MAX_EDGE) || h > u64::from(MAX_EDGE) || w * h > MAX_PIXELS {
        return Err(PortraitError::TooLarge);
    }
    Ok(())
}

fn decode_png(bytes: &[u8]) -> Result<Pixels, PortraitError> {
    let limits = png::Limits {
        bytes: (MAX_PIXELS * 8) as usize,
    };
    let mut decoder = png::Decoder::new_with_limits(bytes, limits);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| PortraitError::Damaged)?;
    let (w, h) = (reader.info().width, reader.info().height);
    check_size(u64::from(w), u64::from(h))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|_| PortraitError::Damaged)?;
    let data = buf
        .get(..frame.buffer_size())
        .ok_or(PortraitError::Damaged)?;
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return Err(PortraitError::Unsupported),
    };
    pixels(frame.width, frame.height, rgba)
}

fn decode_jpeg(bytes: &[u8]) -> Result<Pixels, PortraitError> {
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let options = DecoderOptions::default()
        .set_max_width(MAX_EDGE as usize)
        .set_max_height(MAX_EDGE as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder =
        zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);
    decoder
        .decode_headers()
        .map_err(|_| PortraitError::Damaged)?;
    let (w, h) = decoder.dimensions().ok_or(PortraitError::Damaged)?;
    check_size(w as u64, h as u64)?;
    let rgba = decoder.decode().map_err(|_| PortraitError::Damaged)?;
    pixels(w as u32, h as u32, rgba)
}

fn pixels(width: u32, height: u32, rgba: Vec<u8>) -> Result<Pixels, PortraitError> {
    if rgba.len() != width as usize * height as usize * 4 {
        return Err(PortraitError::Damaged);
    }
    Ok(Pixels {
        width,
        height,
        rgba,
    })
}

/// The middle square of `p`.
fn square(p: &Pixels) -> Pixels {
    let side = p.width.min(p.height);
    let (x0, y0) = ((p.width - side) / 2, (p.height - side) / 2);
    let row = p.width as usize * 4;
    let mut rgba = Vec::with_capacity(side as usize * side as usize * 4);
    for y in y0..y0 + side {
        let start = y as usize * row + x0 as usize * 4;
        rgba.extend_from_slice(&p.rgba[start..start + side as usize * 4]);
    }
    Pixels {
        width: side,
        height: side,
        rgba,
    }
}

/// Shrinks `p` so that its longer edge is at most `edge` (box filter; smaller ones stay).
fn shrink(p: &Pixels, edge: u32) -> Pixels {
    let longer = p.width.max(p.height);
    if longer <= edge {
        return p.clone();
    }
    let w = (u64::from(p.width) * u64::from(edge) / u64::from(longer)).max(1) as u32;
    let h = (u64::from(p.height) * u64::from(edge) / u64::from(longer)).max(1) as u32;
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let (y0, y1) = span(y, h, p.height);
        for x in 0..w {
            let (x0, x1) = span(x, w, p.width);
            let mut sum = [0u64; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy as usize * p.width as usize + sx as usize) * 4;
                    for (k, s) in sum.iter_mut().enumerate() {
                        *s += u64::from(p.rgba[i + k]);
                    }
                }
            }
            let n = u64::from((y1 - y0) * (x1 - x0)).max(1);
            out.extend(sum.iter().map(|s| (s / n) as u8));
        }
    }
    Pixels {
        width: w,
        height: h,
        rgba: out,
    }
}

fn span(i: u32, small: u32, big: u32) -> (u32, u32) {
    let a = (u64::from(i) * u64::from(big) / u64::from(small)) as u32;
    let b = (u64::from(i + 1) * u64::from(big) / u64::from(small)) as u32;
    (a, b.max(a + 1).min(big))
}

/// `p` as a PNG (RGB when every pixel is opaque).
fn encode(p: &Pixels) -> Option<Vec<u8>> {
    let opaque = p.rgba.chunks_exact(4).all(|px| px[3] == 255);
    let (color, data) = if opaque {
        let rgb = p.rgba.chunks_exact(4).flat_map(|px| [px[0], px[1], px[2]]);
        (png::ColorType::Rgb, rgb.collect())
    } else {
        (png::ColorType::Rgba, p.rgba.clone())
    };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, p.width, p.height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&data).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
#[path = "portrait_tests.rs"]
mod tests;
