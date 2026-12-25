//! A picture as the bytes of a new file: JPEG for a photo, PNG for everything else. The new
//! file carries the pixels and nothing of what the old one said about where and with what
//! the picture was taken.

use crate::decode::Picture;
use image::codecs::{jpeg::JpegEncoder, png::PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

/// How good a JPEG is written (of 100): a second pass over a photo stays invisible.
const QUALITY: u8 = 92;

/// The kinds written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A photo.
    Jpeg,
    /// Everything else.
    Png,
}

impl Kind {
    /// The kind a file called `name` is, by its ending.
    pub fn of(name: &str) -> Option<Kind> {
        let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ending.as_str() {
            "jpg" | "jpeg" | "jfif" => Some(Kind::Jpeg),
            "png" => Some(Kind::Png),
            _ => None,
        }
    }

    fn ending(self) -> &'static str {
        match self {
            Kind::Jpeg => "jpg",
            Kind::Png => "png",
        }
    }
}

/// The name suggested for the changed picture from the file `name`: `named` is its stem as the
/// language marks a changed copy. A photo stays a JPEG, all else becomes a PNG.
pub fn suggested(name: &str, named: impl Fn(&str) -> String) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let kind = Kind::of(name).unwrap_or(Kind::Png);
    format!("{}.{}", named(stem), kind.ending())
}

/// The bytes of `picture` for a file called `name`; a name of another kind gets a PNG. What
/// shines through is white in a JPEG.
pub fn encode(picture: &Picture, name: &str) -> Option<Vec<u8>> {
    let (w, h) = (picture.width, picture.height);
    let mut out = Vec::new();
    match Kind::of(name).unwrap_or(Kind::Png) {
        Kind::Png => {
            let color = ExtendedColorType::Rgba8;
            let encoder = PngEncoder::new(&mut out);
            encoder.write_image(&picture.rgba(), w, h, color).ok()?;
        }
        Kind::Jpeg => {
            let on_white = |c: u8, a: u8| {
                let (c, a) = (u32::from(c), u32::from(a));
                ((c * a + 255 * (255 - a) + 127) / 255) as u8
            };
            let pixels = picture.rows().flat_map(|row| row.chunks_exact(4));
            let rgb: Vec<u8> = pixels
                .flat_map(|p| [p[0], p[1], p[2]].map(|c| on_white(c, p[3])))
                .collect();
            let encoder = JpegEncoder::new_with_quality(&mut out, QUALITY);
            encoder
                .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
                .ok()?;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::decode;

    #[test]
    fn a_photo_stays_a_photo_and_all_else_becomes_a_png() {
        let marked = |stem: &str| format!("{stem} (edited)");
        assert_eq!(suggested("Beach.JPG", marked), "Beach (edited).jpg");
        assert_eq!(suggested("plan.v2.svg", marked), "plan.v2 (edited).png");
        assert_eq!(suggested("صورة", marked), "صورة (edited).png");
    }

    #[test]
    fn the_new_file_holds_the_same_picture() {
        let rgba = (0..64u32 * 48)
            .flat_map(|i| [(i % 64 * 4) as u8, (i / 64 * 5) as u8, 90, 255])
            .collect();
        let p = Picture::new(64, 48, rgba).unwrap();
        assert_eq!(decode(&encode(&p, "a.png").unwrap()).unwrap(), p);
        assert_eq!(decode(&encode(&p, "without ending").unwrap()).unwrap(), p);
        let photo = encode(&p, "a.jpeg").unwrap();
        assert!(photo.starts_with(&[0xff, 0xd8]));
        let back = decode(&photo).unwrap();
        assert_eq!((back.width, back.height), (64, 48));
        let far = |(a, b): (&u8, &u8)| u32::from(a.abs_diff(*b));
        let (old, new) = (p.rgba(), back.rgba());
        let off: u32 = old.iter().zip(new.iter()).map(far).sum();
        assert!(off / (64 * 48 * 4) < 4, "{off}");
        // what shines through becomes white, not black
        let clear = Picture::new(8, 8, vec![0; 8 * 8 * 4]).unwrap();
        let white = decode(&encode(&clear, "a.jpg").unwrap()).unwrap();
        assert!(white.rgba().iter().all(|c| *c > 250));
    }
}
