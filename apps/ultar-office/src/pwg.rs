//! PWG raster (PWG 5102.4), the page format every IPP Everywhere printer takes: the
//! synchronisation word `RaS2`, then per page a 1796-byte header (big-endian) and the lines,
//! each compressed as PWG asks (a line repeat count, then runs of equal pixels and of literal
//! pixels). 8 bits per colour, sRGB or sGray, chunky.
//!
//! An app draws each page at the printer's resolution and writes it here when the printer does
//! not take PDF itself (`ultar-printing`). The back of a sheet is written the way round the
//! printer wants it ([`Turn`]).

use std::io::{self, Write};

/// The start of a PWG raster stream.
pub const SYNC: &[u8; 4] = b"RaS2";
/// Size of a page header.
pub const HEADER_LEN: usize = 1796;
/// `ColorSpace` sGray.
const SGRAY: u32 = 18;
/// `ColorSpace` sRGB.
const SRGB: u32 = 19;

/// The sides of the paper that are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sides {
    /// Only the front.
    #[default]
    One,
    /// Both, turned over the long edge (as a book).
    LongEdge,
    /// Both, turned over the short edge (as a pad).
    ShortEdge,
}

/// Which way round a page is written (`CrossFeedTransform`, `FeedTransform`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Turn {
    /// Each line from its end to its start.
    pub across: bool,
    /// The lines from the last to the first.
    pub along: bool,
}

/// One page as the printer gets it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Page {
    /// Resolution in dots per inch (both directions).
    pub dpi: u32,
    /// Width and height in pixels.
    pub pixels: (u32, u32),
    /// Width and height of the sheet in points (1/72 inch).
    pub size_pt: (u32, u32),
    /// sRGB (`true`) or sGray.
    pub color: bool,
    /// Pages in the whole document.
    pub total: u32,
    /// The sides that are printed.
    pub sides: Sides,
    /// Which way round this page is written (the back of a sheet).
    pub turn: Turn,
}

impl Page {
    /// Bytes per pixel.
    pub fn depth(&self) -> usize {
        if self.color {
            3
        } else {
            1
        }
    }

    /// Bytes per line.
    pub fn line_len(&self) -> usize {
        self.pixels.0 as usize * self.depth()
    }
}

fn put(h: &mut [u8], at: usize, value: u32) {
    h[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn put_text(h: &mut [u8], at: usize, text: &str) {
    let bytes = text.as_bytes();
    let n = bytes.len().min(63);
    h[at..at + n].copy_from_slice(&bytes[..n]);
}

/// The PWG name of the sheet (`iso_a4_210x297mm`, `na_letter_8.5x11in`), empty for others.
fn size_name(size_pt: (u32, u32)) -> &'static str {
    let near = |a: u32, b: u32| a.abs_diff(b) <= 2;
    match size_pt {
        (w, h) if near(w, 595) && near(h, 842) => "iso_a4_210x297mm",
        (w, h) if near(w, 612) && near(h, 792) => "na_letter_8.5x11in",
        (w, h) if near(w, 842) && near(h, 1191) => "iso_a3_297x420mm",
        (w, h) if near(w, 420) && near(h, 595) => "iso_a5_148x210mm",
        _ => "",
    }
}

/// The page header (PWG 5102.4 §4.3).
pub fn header(p: &Page) -> Vec<u8> {
    let way = |turned: bool| if turned { u32::MAX } else { 1 };
    let mut h = vec![0u8; HEADER_LEN];
    put_text(&mut h, 0, "PwgRaster");
    put(&mut h, 272, u32::from(p.sides != Sides::One)); // Duplex
    put(&mut h, 276, p.dpi);
    put(&mut h, 280, p.dpi);
    put(&mut h, 340, 1); // NumCopies: the job's copies apply
    put(&mut h, 352, p.size_pt.0);
    put(&mut h, 356, p.size_pt.1);
    put(&mut h, 368, u32::from(p.sides == Sides::ShortEdge)); // Tumble
    put(&mut h, 372, p.pixels.0);
    put(&mut h, 376, p.pixels.1);
    put(&mut h, 384, 8);
    put(&mut h, 388, 8 * p.depth() as u32);
    put(&mut h, 392, p.line_len() as u32);
    put(&mut h, 400, if p.color { SRGB } else { SGRAY });
    put(&mut h, 420, p.depth() as u32);
    put(&mut h, 452, p.total);
    put(&mut h, 456, way(p.turn.across)); // CrossFeedTransform
    put(&mut h, 460, way(p.turn.along)); // FeedTransform
    put(&mut h, 480, 0x00ff_ffff); // AlternatePrimary
    put_text(&mut h, 1732, size_name(p.size_pt));
    h
}

/// Appends one line, compressed: runs of 2 to 128 equal pixels as `count - 1` and the pixel,
/// 2 to 128 different ones as `257 - count` and the pixels, a single one as `0` and it.
pub fn encode_line(line: &[u8], depth: usize, out: &mut Vec<u8>) {
    let px: Vec<&[u8]> = line.chunks_exact(depth).collect();
    let mut i = 0;
    while i < px.len() {
        let same = px[i..]
            .iter()
            .take(128)
            .take_while(|p| **p == px[i])
            .count();
        if same >= 2 {
            out.push((same - 1) as u8);
            out.extend_from_slice(px[i]);
            i += same;
            continue;
        }
        // literal pixels until two equal ones follow (or 128 are gathered)
        let mut n = 1;
        while i + n < px.len() && n < 128 && (i + n + 1 >= px.len() || px[i + n] != px[i + n + 1]) {
            n += 1;
        }
        if n == 1 {
            out.push(0);
        } else {
            out.push((257 - n) as u8);
        }
        for p in &px[i..i + n] {
            out.extend_from_slice(p);
        }
        i += n;
    }
}

/// Writes one page: header and lines (`pixels`: the page's lines, top first, sRGB or sGray
/// as [`Page::color`] says; [`Page::turn`] is done here). Equal lines that follow each other
/// are written once.
pub fn write_page<W: Write + ?Sized>(out: &mut W, p: &Page, pixels: &[u8]) -> io::Result<()> {
    let len = p.line_len();
    if len == 0 || pixels.len() != len * p.pixels.1 as usize {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    out.write_all(&header(p))?;
    let mut lines: Vec<&[u8]> = pixels.chunks_exact(len).collect();
    if p.turn.along {
        lines.reverse();
    }
    let mut buf = Vec::with_capacity(len + len / 64 + 8);
    let mut mirrored = Vec::new();
    let mut y = 0;
    while y < lines.len() {
        let repeat = lines[y..]
            .iter()
            .take(256)
            .take_while(|l| **l == lines[y])
            .count();
        buf.clear();
        buf.push((repeat - 1) as u8);
        if p.turn.across {
            mirrored.clear();
            for px in lines[y].chunks_exact(p.depth()).rev() {
                mirrored.extend_from_slice(px);
            }
            encode_line(&mirrored, p.depth(), &mut buf);
        } else {
            encode_line(lines[y], p.depth(), &mut buf);
        }
        out.write_all(&buf)?;
        y += repeat;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the lines back as a PWG reader does.
    fn decode(mut data: &[u8], p: &Page) -> Vec<u8> {
        let d = p.depth();
        let mut out = Vec::new();
        while out.len() < p.line_len() * p.pixels.1 as usize {
            let repeat = usize::from(data[0]) + 1;
            data = &data[1..];
            let mut line = Vec::new();
            while line.len() < p.line_len() {
                let c = data[0];
                data = &data[1..];
                if c < 128 {
                    for _ in 0..=c {
                        line.extend_from_slice(&data[..d]);
                    }
                    data = &data[d..];
                } else {
                    let n = 257 - usize::from(c);
                    line.extend_from_slice(&data[..n * d]);
                    data = &data[n * d..];
                }
            }
            for _ in 0..repeat {
                out.extend_from_slice(&line);
            }
        }
        assert!(data.is_empty(), "nothing left over");
        out
    }

    #[test]
    fn the_header_has_the_fields_where_pwg_puts_them() {
        let p = Page {
            dpi: 300,
            pixels: (2480, 3508),
            size_pt: (595, 842),
            color: true,
            total: 3,
            ..Page::default()
        };
        let h = header(&p);
        assert_eq!(h.len(), HEADER_LEN);
        assert_eq!(&h[..10], b"PwgRaster\0");
        let at = |o: usize| u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
        assert_eq!((at(276), at(280), at(372), at(376)), (300, 300, 2480, 3508));
        assert_eq!(
            (at(384), at(388), at(392), at(400), at(420)),
            (8, 24, 7440, 19, 3)
        );
        assert_eq!((at(352), at(356), at(452)), (595, 842, 3));
        assert_eq!(&h[1732..1748], b"iso_a4_210x297mm");
        assert_eq!((at(272), at(368), at(456), at(460)), (0, 0, 1, 1));
        let back = Page {
            sides: Sides::ShortEdge,
            turn: Turn {
                across: true,
                along: false,
            },
            ..p
        };
        let h = header(&back);
        let at = |o: usize| u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
        assert_eq!((at(272), at(368), at(456), at(460)), (1, 1, u32::MAX, 1));
    }

    #[test]
    fn the_back_of_a_sheet_is_written_the_way_round_the_printer_wants_it() {
        for color in [false, true] {
            let mut p = Page {
                dpi: 72,
                pixels: (3, 2),
                size_pt: (3, 2),
                color,
                total: 2,
                sides: Sides::LongEdge,
                ..Page::default()
            };
            let d = p.depth() as u8;
            // each pixel its own value; in colour the three parts keep their order
            let px = |n: u8| (0..d).map(move |c| n * 10 + c).collect::<Vec<u8>>();
            let page = |order: [u8; 6]| order.into_iter().flat_map(px).collect::<Vec<u8>>();
            for (across, along, order) in [
                (false, false, [1, 2, 3, 4, 5, 6]),
                (true, false, [3, 2, 1, 6, 5, 4]),
                (false, true, [4, 5, 6, 1, 2, 3]),
                (true, true, [6, 5, 4, 3, 2, 1]),
            ] {
                p.turn = Turn { across, along };
                let mut out = Vec::new();
                write_page(&mut out, &p, &page([1, 2, 3, 4, 5, 6])).unwrap();
                assert_eq!(decode(&out[HEADER_LEN..], &p), page(order), "{:?}", p.turn);
            }
        }
    }

    #[test]
    fn lines_come_back_as_they_were() {
        for color in [false, true] {
            let p = Page {
                dpi: 72,
                pixels: (301, 40),
                size_pt: (301, 40),
                color,
                total: 1,
                ..Page::default()
            };
            let d = p.depth();
            let mut pixels = vec![255u8; p.line_len() * 40];
            for y in 0..40usize {
                for x in 0..301usize {
                    let v = match y {
                        0..=9 => 255,                         // white, repeated lines
                        10..=19 => ((x * 7 + y) % 251) as u8, // all different
                        20..=29 => {
                            if x % 3 == 0 {
                                0
                            } else {
                                255
                            }
                        }
                        _ => (x / 129) as u8 * 40, // runs longer than 128
                    };
                    for c in 0..d {
                        pixels[(y * 301 + x) * d + c] = v.wrapping_add(c as u8);
                    }
                }
            }
            let mut out = Vec::new();
            write_page(&mut out, &p, &pixels).unwrap();
            assert_eq!(&out[..HEADER_LEN], &header(&p)[..]);
            assert_eq!(decode(&out[HEADER_LEN..], &p), pixels, "colour {color}");
            assert!(out.len() < HEADER_LEN + pixels.len(), "compressed");
        }
        let p = Page {
            dpi: 72,
            pixels: (2, 2),
            size_pt: (2, 2),
            color: false,
            total: 1,
            ..Page::default()
        };
        assert!(write_page(&mut Vec::new(), &p, &[0; 3]).is_err());
    }
}
