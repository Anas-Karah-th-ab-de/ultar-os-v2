//! Picture files as the recognition takes them.

use crate::Picture;
use ultar_bus::messages::ocr::{Coding, MAX_SIDE};

/// Whether a picture of this size is taken.
fn fits(w: usize, h: usize) -> bool {
    let max = MAX_SIDE as usize;
    (1..=max).contains(&w) && (1..=max).contains(&h)
}

fn jpeg(data: &[u8]) -> Option<Picture> {
    let cursor = zune_jpeg::zune_core::bytestream::ZCursor::new(data);
    let mut d = zune_jpeg::JpegDecoder::new(cursor);
    d.decode_headers().ok()?;
    let (w, h) = d.dimensions()?;
    if !fits(w, h) {
        return None;
    }
    let rgb = d.decode().ok()?;
    Picture::new(w, h, rgb)
}

fn png(data: &[u8]) -> Option<Picture> {
    let mut decoder = png::Decoder::new(data);
    // palettes, 16 bit and gray with few bits all become 8 bit colour or gray
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (w, h) = (reader.info().width as usize, reader.info().height as usize);
    if !fits(w, h) {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let step = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Indexed => return None,
    };
    let mut rgb = Vec::with_capacity(w * h * 3);
    for p in buf[..info.buffer_size()].chunks_exact(step) {
        match step {
            1 | 2 => rgb.extend_from_slice(&[p[0], p[0], p[0]]),
            _ => rgb.extend_from_slice(&p[..3]),
        }
    }
    Picture::new(w, h, rgb)
}

/// The picture in a file of `coding`; `None`: not such a picture, or too large.
pub fn decode(coding: Coding, data: &[u8]) -> Option<Picture> {
    match coding {
        Coding::Jpeg => jpeg(data),
        Coding::Png => png(data),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn png_of(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(color);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(data).unwrap();
        }
        out
    }

    #[test]
    fn png_files_of_every_kind_become_colour() {
        let rgb = png_of(2, 1, png::ColorType::Rgb, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(decode(Coding::Png, &rgb).unwrap().rgb, [1, 2, 3, 4, 5, 6]);
        let rgba = png_of(1, 1, png::ColorType::Rgba, &[9, 8, 7, 255]);
        assert_eq!(decode(Coding::Png, &rgba).unwrap().rgb, [9, 8, 7]);
        let gray = png_of(1, 2, png::ColorType::Grayscale, &[50, 60]);
        assert_eq!(
            decode(Coding::Png, &gray).unwrap().rgb,
            [50, 50, 50, 60, 60, 60]
        );
    }

    #[test]
    fn jpeg_files_are_read_and_rubbish_is_refused() {
        let mut jpeg = Vec::new();
        let enc = jpeg_encoder::Encoder::new(&mut jpeg, 90);
        enc.encode(&[200u8; 16 * 8 * 3], 16, 8, jpeg_encoder::ColorType::Rgb)
            .unwrap();
        let p = decode(Coding::Jpeg, &jpeg).unwrap();
        assert_eq!((p.w, p.h), (16, 8));
        assert!(decode(Coding::Png, &jpeg).is_none(), "wrong coding");
        assert!(decode(Coding::Jpeg, b"nothing").is_none());
        assert!(decode(Coding::Png, &[]).is_none());
    }
}
