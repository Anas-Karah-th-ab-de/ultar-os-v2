//! The symbol of a Windows program as a PNG: from an `.ico` file (`msi.rs`) or the icon resources of a
//! program (`pe.rs`). Large pictures lie there as PNG, older ones as device-independent bitmaps (32,
//! 24, 8, 4 or 1 bit a pixel, with a mask), which become a PNG here. Everything is bounded: at most
//! [`MAX_SIDE`] pixels a side, [`MAX_ICON`] bytes a picture; a damaged picture is no picture.

use crate::pe::MAX_ICON;
use std::io::Write;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Largest side of an icon.
const MAX_SIDE: usize = 256;
/// Most pictures of an `.ico` looked at.
const MAX_PICTURES: usize = 64;

fn le16(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes([s[0], s[1]])))
}

fn le32(b: &[u8], at: usize) -> Option<usize> {
    let s = b.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok()
}

/// The largest picture of the `.ico` file `ico` as a PNG.
pub fn of_file(ico: &[u8]) -> Option<Vec<u8>> {
    if le16(ico, 0)? != 0 || le16(ico, 2)? != 1 {
        return None;
    }
    let pictures = (0..le16(ico, 4)?.min(MAX_PICTURES)).filter_map(|i| {
        let entry = 6 + 16 * i;
        let (len, at) = (le32(ico, entry + 8)?, le32(ico, entry + 12)?);
        ico.get(at..at.checked_add(len)?)
    });
    largest(pictures)
}

/// The largest of `pictures` (each a PNG or a bitmap of an icon) as a PNG; of equal ones the PNG.
pub fn largest<'a>(pictures: impl Iterator<Item = &'a [u8]>) -> Option<Vec<u8>> {
    let mut all: Vec<(usize, bool, &[u8])> = pictures
        .filter(|p| p.len() <= MAX_ICON)
        .filter_map(|p| Some((side(p)?, p.starts_with(PNG), p)))
        .collect();
    all.sort_by_key(|(side, png, _)| std::cmp::Reverse((*side, *png)));
    // (a damaged one gives way to the next)
    all.into_iter().find_map(|(_, png, p)| {
        if png {
            Some(p.to_vec())
        } else {
            bitmap(p)
        }
    })
}

/// The width of a picture without reading it whole.
fn side(p: &[u8]) -> Option<usize> {
    if p.starts_with(PNG) {
        let s = p.get(16..20);
        // a PNG too short to say so is still the program's: the smallest
        return Some(s.map_or(0, |s| {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize
        }));
    }
    let width = le32(p, 4)?;
    (le32(p, 0)? >= 40 && (1..=MAX_SIDE).contains(&width)).then_some(width)
}

/// The bitmap of an icon (`BITMAPINFOHEADER`, the picture and its mask, both from the bottom up) as
/// a PNG.
fn bitmap(b: &[u8]) -> Option<Vec<u8>> {
    let (header, width, double) = (le32(b, 0)?, le32(b, 4)?, le32(b, 8)?);
    let (bits, packed) = (le16(b, 14)?, le32(b, 16)?);
    // the height counts the picture and its mask
    let height = double / 2;
    let sides = 1..=MAX_SIDE;
    if packed != 0 || !sides.contains(&width) || !sides.contains(&height) || header > 124 {
        return None;
    }
    let colours = match (bits, le32(b, 32)?) {
        (1 | 4 | 8, 0) => 1 << bits,
        (1 | 4 | 8, n) if n <= 1 << bits => n,
        (24 | 32, _) => 0,
        _ => return None,
    };
    let palette = b.get(header..header.checked_add(4 * colours)?)?;
    let row = |bits: usize| (width * bits).div_ceil(32) * 4;
    let picture = b.get(header + 4 * colours..)?;
    let (pixels, rest) = (
        picture.get(..row(bits) * height)?,
        picture.get(row(bits) * height..)?,
    );
    let mask = rest.get(..row(1) * height);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in (0..height).rev() {
        let line = &pixels[row(bits) * y..][..row(bits)];
        for x in 0..width {
            let (bgr, alpha) = match bits {
                32 | 24 => {
                    let p = &line[x * bits / 8..];
                    (&p[..3], if bits == 32 { p[3] } else { 255 })
                }
                _ => {
                    let bit = x * bits;
                    let shift = 8 - bits - bit % 8;
                    let index = usize::from(line[bit / 8] >> shift) & ((1 << bits) - 1);
                    (palette.get(4 * index..4 * index + 3)?, 255)
                }
            };
            let out = mask.is_some_and(|m| m[row(1) * y + x / 8] >> (7 - x % 8) & 1 == 1);
            let alpha = if out && bits != 32 { 0 } else { alpha };
            rgba.extend([bgr[2], bgr[1], bgr[0], alpha]);
        }
    }
    // 32 bits without any alpha: an old picture whose mask alone says what is seen
    if bits == 32 && rgba.chunks_exact(4).all(|p| p[3] == 0) {
        for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % width, height - 1 - i / width);
            let out = mask.is_some_and(|m| m[row(1) * y + x / 8] >> (7 - x % 8) & 1 == 1);
            p[3] = if out { 0 } else { 255 };
        }
    }
    png(width, height, &rgba)
}

/// A PNG of `rgba` (8 bits a channel, no filter).
fn png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    for line in rgba.chunks_exact(width * 4) {
        packed.write_all(&[0]).ok()?;
        packed.write_all(line).ok()?;
    }
    let mut head = Vec::new();
    head.extend(u32::try_from(width).ok()?.to_be_bytes());
    head.extend(u32::try_from(height).ok()?.to_be_bytes());
    head.extend([8, 6, 0, 0, 0]);
    let mut out = PNG.to_vec();
    for (kind, data) in [
        (b"IHDR", head),
        (b"IDAT", packed.finish().ok()?),
        (b"IEND", Vec::new()),
    ] {
        out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
        let mut sum = flate2::Crc::new();
        sum.update(kind);
        sum.update(&data);
        out.extend(kind);
        out.extend(data);
        out.extend(sum.sum().to_be_bytes());
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Read;

    /// A bitmap of an icon: two by two pixels, red, green / blue, masked out.
    pub(crate) fn small(bits: u16) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [40u32, 2, 4] {
            b.extend(v.to_le_bytes());
        }
        b.extend(1u16.to_le_bytes());
        b.extend(bits.to_le_bytes());
        b.extend([0; 24]);
        let (red, green, blue) = ([0, 0, 255], [0, 255, 0], [255, 0, 0]);
        match bits {
            // from the bottom up
            24 => {
                for line in [[blue, [9, 9, 9]], [red, green]] {
                    b.extend(line.concat());
                    b.extend([0; 2]);
                }
            }
            4 => {
                for c in [red, green, blue] {
                    b.extend(c);
                    b.push(0);
                }
                b.extend([0; 13 * 4]);
                b.extend([0x20, 0, 0, 0, 0x01, 0, 0, 0]);
            }
            _ => {
                for p in [blue, [9, 9, 9], red, green] {
                    b.extend(p);
                    b.push(0);
                }
            }
        }
        // the mask: bottom right is out
        b.extend([0x40, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    /// An `.ico` file of `pictures`.
    pub(crate) fn file(pictures: &[&[u8]]) -> Vec<u8> {
        let mut out = vec![0, 0, 1, 0, pictures.len() as u8, 0];
        let mut at = 6 + 16 * pictures.len();
        for p in pictures {
            out.extend([0; 8]);
            out.extend((p.len() as u32).to_le_bytes());
            out.extend((at as u32).to_le_bytes());
            at += p.len();
        }
        out.extend(pictures.concat());
        out
    }

    /// The pixels of a PNG made here (its one IDAT, no filter).
    fn pixels(png: &[u8]) -> Vec<u8> {
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(&png[41..41 + len])
            .read_to_end(&mut raw)
            .unwrap();
        raw.chunks_exact(9).flat_map(|l| l[1..].to_vec()).collect()
    }

    #[test]
    fn bitmaps_of_every_depth_become_the_same_picture() {
        for bits in [4, 24, 32] {
            let png = of_file(&file(&[&small(bits)])).unwrap();
            let p = pixels(&png);
            assert_eq!(p[..8], [255, 0, 0, 255, 0, 255, 0, 255], "{bits} bits");
            assert_eq!(p[8..12], [0, 0, 255, 255], "{bits} bits");
            assert_eq!(p[15], 0, "{bits} bits: masked out");
        }
    }

    #[test]
    fn the_largest_picture_is_taken_and_a_damaged_one_gives_way() {
        let mut big = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        big.extend(64u32.to_be_bytes());
        assert_eq!(of_file(&file(&[&small(24), &big])), Some(big.clone()));
        // a bitmap that promises more than it holds
        let mut short = small(24);
        short[4] = 200;
        let png = of_file(&file(&[&short, &small(24)])).unwrap();
        assert_eq!(pixels(&png).len(), 16);
        assert_eq!(of_file(&file(&[&short])), None);
        assert_eq!(of_file(b"\0\0\x01\0"), None);
        assert_eq!(of_file(b"no icon at all"), None);
    }

    #[test]
    fn fuzz() {
        let mut rng = crate::winread::Rng(0x1c0_1c0);
        for bits in [4, 24, 32] {
            let base = file(&[&small(bits)]);
            for _ in 0..4000 {
                let mut f = base.clone();
                for _ in 0..1 + rng.below(6) {
                    let at = rng.below(f.len());
                    f[at] = rng.step() as u8;
                }
                if rng.below(8) == 0 {
                    f.truncate(rng.below(f.len()));
                }
                if let Some(png) = of_file(&f) {
                    assert!(png.starts_with(PNG));
                }
            }
        }
    }
}
