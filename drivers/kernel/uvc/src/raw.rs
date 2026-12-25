//! Uncompressed pictures: YUY2 (4:2:2, two pixels in Y0 U Y1 V) and NV12 (4:2:0, all Y, then U V for every four pixels).
//! Brightness and colour lie in 16–235 and 16–240 (BT.601, what the video class says when a camera names nothing else);
//! a JPEG has them in 0–255 ([`Picture::ycbcr`]).

use crate::layout::Kind;
use alloc::vec::Vec;

/// First octets of an uncompressed picture as it is handed on: `UROH`, the format's four letters, width and height
/// (little endian, 16 bits each), four zero octets.
pub const HEAD: usize = 16;
const MAGIC: &[u8; 4] = b"UROH";
/// Most pixels of an uncompressed picture taken (1280×720), and the octets of such a one with its head.
pub const PIXELS_MAX: usize = 1280 * 720;
/// See [`PIXELS_MAX`].
pub const MOST: usize = HEAD + PIXELS_MAX * 2;

impl Kind {
    /// Its four letters.
    fn letters(self) -> &'static [u8; 4] {
        match self {
            Kind::Mjpeg => b"MJPG",
            Kind::Yuy2 => b"YUY2",
            Kind::Nv12 => b"NV12",
        }
    }

    /// Octets of a picture of `w`×`h` pixels; `None`: as many as the camera needs (MJPEG), a size with an odd side, or one
    /// that is too large.
    pub fn octets(self, w: u16, h: u16) -> Option<usize> {
        let pixels = usize::from(w) * usize::from(h);
        let sound =
            w.is_multiple_of(2) && h.is_multiple_of(2) && pixels > 0 && pixels <= PIXELS_MAX;
        match self {
            Kind::Mjpeg => None,
            Kind::Yuy2 => sound.then_some(pixels * 2),
            Kind::Nv12 => sound.then_some(pixels * 3 / 2),
        }
    }
}

/// The head of a picture of this kind and size.
pub fn head(kind: Kind, w: u16, h: u16) -> [u8; HEAD] {
    let mut b = [0; HEAD];
    b[..4].copy_from_slice(MAGIC);
    b[4..8].copy_from_slice(kind.letters());
    b[8..10].copy_from_slice(&w.to_le_bytes());
    b[10..12].copy_from_slice(&h.to_le_bytes());
    b
}

/// An uncompressed picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture<'a> {
    /// [`Kind::Yuy2`] or [`Kind::Nv12`].
    pub kind: Kind,
    /// Pixels in a row.
    pub width: u16,
    /// Rows.
    pub height: u16,
    data: &'a [u8],
}

/// Reads an uncompressed picture with its head; `None`: it is none, or not whole.
pub fn read(bytes: &[u8]) -> Option<Picture<'_>> {
    let (head, data) = (bytes.get(..HEAD)?, &bytes[HEAD..]);
    let kind = [Kind::Yuy2, Kind::Nv12]
        .into_iter()
        .find(|k| head[4..8] == *k.letters())?;
    let word = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let (width, height) = (word(8), word(10));
    let whole = head[..4] == *MAGIC
        && head[12..] == [0; 4]
        && kind.octets(width, height) == Some(data.len());
    whole.then_some(Picture {
        kind,
        width,
        height,
        data,
    })
}

/// `v` in a range of `span` values around `middle` (there: `to`), stretched to 256 values.
fn wide(v: u8, middle: i32, span: i32, to: i32) -> u8 {
    (((i32::from(v) - middle) * 255 + span / 2).div_euclid(span) + to).clamp(0, 255) as u8
}

impl Picture<'_> {
    /// Brightness and the two colours of the pixel in column `x`, row `y`, as the camera gave them.
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let w = usize::from(self.width);
        match self.kind {
            Kind::Nv12 => {
                let c = w * usize::from(self.height) + y / 2 * w + x / 2 * 2;
                [self.data[y * w + x], self.data[c], self.data[c + 1]]
            }
            _ => {
                let pair = (y * w + x / 2 * 2) * 2;
                [
                    self.data[pair + x % 2 * 2],
                    self.data[pair + 1],
                    self.data[pair + 3],
                ]
            }
        }
    }

    /// Y, Cb, Cr of every pixel, three octets each, in the range of a JPEG.
    pub fn ycbcr(&self) -> Vec<u8> {
        // (worked out once for each of the 256 values)
        let table = |middle: i32, span: i32, to: i32| -> [u8; 256] {
            core::array::from_fn(|v| wide(v as u8, middle, span, to))
        };
        let (light, colour) = (table(16, 219, 0), table(128, 224, 128));
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        let mut out = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let [l, u, v] = self.at(x, y);
                out.extend_from_slice(&[
                    light[usize::from(l)],
                    colour[usize::from(u)],
                    colour[usize::from(v)],
                ]);
            }
        }
        out
    }
}
