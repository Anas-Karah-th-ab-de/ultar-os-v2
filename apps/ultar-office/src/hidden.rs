//! Text nobody sees and every viewer finds: the words of a scanned page laid over its picture
//! (text render mode 3, PDF 32000-1:2008 §9.3.6), so that the page can be searched, selected and
//! copied. The writer of new files ([`crate::pdfout`]) and the changes to a file
//! ([`crate::pdfedit`]) draw it alike.
//!
//! The font has no shapes: one empty glyph for every character, half as wide as it is high. The
//! code of a character is its UTF-16 unit, so any script goes. A word is stretched to the width it
//! has on the picture, and a blank stands between two words. As in every printed PDF the
//! characters are drawn from left to right as they are seen; an Arabic word therefore begins with
//! its last letter ([`crate::pdf_text::turned`]), and a viewer turns it when it reads.

use crate::pdf_text::{arabic, turned};
use hayro::kurbo::Affine;
use std::fmt::Write as _;

/// A word on a line.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HiddenWord {
    /// Its text, as it is read.
    pub text: String,
    /// Where it begins and ends on the line, as parts of the line's length from the left (0..=1).
    pub from: f32,
    pub to: f32,
}

/// A line of hidden text.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HiddenLine {
    pub words: Vec<HiddenWord>,
    /// Its lower left corner as it is read, in points from the lower left of the page.
    pub at: (f32, f32),
    /// Its length and its height in points.
    pub size: (f32, f32),
    /// Which way it runs: radians, counterclockwise from level.
    pub turn: f32,
}

/// How many objects the font takes in a file.
pub(crate) const OBJECTS: usize = 6;
/// Its name.
const NAME: &str = "UltarHidden";
/// Units per em, the advance of every character and how far the em reaches above and below the
/// baseline.
const EM: i16 = 1000;
const ADVANCE: i16 = 500;
const ASCENT: i16 = 800;
const DESCENT: i16 = -200;
/// The narrowest blank between two words, in heights of the line.
const BLANK: f64 = 0.05;

/// The operators that draw `lines` with the font resource `font`. `place`: from points on the page
/// to its user space.
pub(crate) fn draw(lines: &[HiddenLine], font: &str, place: Affine) -> String {
    let mut out = String::from("q BT 3 Tr\n");
    for line in lines {
        draw_line(&mut out, line, font, place);
    }
    out.push_str("ET Q\n");
    out
}

fn draw_line(out: &mut String, line: &HiddenLine, font: &str, place: Affine) {
    let (long, high) = (f64::from(line.size.0), f64::from(line.size.1));
    let mut words: Vec<&HiddenWord> = line.words.iter().collect();
    words.retain(|w| w.to > w.from && !w.text.trim().is_empty());
    if long <= 0.0 || high <= 0.0 || words.is_empty() {
        return;
    }
    words.sort_by(|a, b| a.from.total_cmp(&b.from));
    let up = -f64::from(DESCENT) / f64::from(EM) * high;
    let line_to = place
        * Affine::translate((f64::from(line.at.0), f64::from(line.at.1)))
        * Affine::rotate(f64::from(line.turn))
        * Affine::translate((0.0, up));
    let _ = writeln!(out, "/{font} {high:.3} Tf");
    let mut put = |text: &str, from: f64, to: f64| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let own = units.len() as f64 * f64::from(ADVANCE) / f64::from(EM) * high;
        let _ = write!(out, "{:.3} Tz", (to - from) / own * 100.0);
        for v in (line_to * Affine::translate((from, 0.0))).as_coeffs() {
            let _ = write!(out, " {v:.4}");
        }
        out.push_str(" Tm <");
        for unit in units {
            let _ = write!(out, "{unit:04X}");
        }
        out.push_str("> Tj\n");
    };
    for (i, word) in words.iter().enumerate() {
        let from = f64::from(word.from) * long;
        let next = words.get(i + 1).map(|n| f64::from(n.from) * long);
        // (two words that touch are cut apart: the blank between them has to have a width)
        let most = next.map_or(long, |n| n - BLANK * high);
        let to = (f64::from(word.to) * long).min(most).max(from + 1e-3);
        put(&as_seen(word.text.trim()), from, to);
        if let Some(next) = next {
            put(" ", to, next.max(to + BLANK * high));
        }
    }
}

/// The characters of a word from left to right.
fn as_seen(word: &str) -> String {
    if arabic(word) {
        turned(word)
    } else {
        word.to_owned()
    }
}

/// An object of the font: its dictionary (without `<<`, `>>` and `/Length`) and, for a stream, its
/// data (packed).
pub(crate) type FontObject = (String, Option<Vec<u8>>);

/// The font's objects, numbered from `first` on; the first one is the font itself.
pub(crate) fn font(first: u32) -> [FontObject; OBJECTS] {
    let at = |i: u32| format!("{} 0 R", first + i);
    let packed = |data: &[u8], dict: &str| {
        let data = miniz_oxide::deflate::compress_to_vec_zlib(data, 9);
        (format!("{dict}/Filter /FlateDecode"), Some(data))
    };
    let file = file();
    let length = format!("/Length1 {} ", file.len());
    [
        (
            format!(
                "/Type /Font /Subtype /Type0 /BaseFont /{NAME} /Encoding /Identity-H \
                 /DescendantFonts [{}] /ToUnicode {}",
                at(1),
                at(2)
            ),
            None,
        ),
        (
            format!(
                "/Type /Font /Subtype /CIDFontType2 /BaseFont /{NAME} /CIDSystemInfo << \
                 /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} \
                 /DW {ADVANCE} /CIDToGIDMap {}",
                at(3),
                at(4)
            ),
            None,
        ),
        packed(to_unicode().as_bytes(), ""),
        (
            format!(
                "/Type /FontDescriptor /FontName /{NAME} /Flags 5 /FontBBox [0 {DESCENT} \
                 {ADVANCE} {ASCENT}] /ItalicAngle 0 /Ascent {ASCENT} /Descent {DESCENT} \
                 /CapHeight 700 /StemV 80 /FontFile2 {}",
                at(5)
            ),
            None,
        ),
        // every character has the one glyph
        packed(&[0u8, 1].repeat(1 << 16), ""),
        packed(&file, &length),
    ]
}

/// Every code stands for itself (a range may only run through its last byte, §9.10.3).
fn to_unicode() -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << \
         /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS \
         def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let rows: Vec<u8> = (0..=255).collect();
    for rows in rows.chunks(100) {
        let _ = writeln!(s, "{} beginbfrange", rows.len());
        for row in rows {
            let _ = writeln!(s, "<{row:02X}00> <{row:02X}FF> <{row:02X}00>");
        }
        s.push_str("endbfrange\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

/// The font file: a TrueType font of two glyphs without a shape.
fn file() -> Vec<u8> {
    let words = |list: &[i16]| -> Vec<u8> { list.iter().flat_map(|v| v.to_be_bytes()).collect() };
    let mut head = words(&[1, 0, 1, 0, 0, 0, 0x5F0F, 0x3CF5, 3, EM]);
    head.extend_from_slice(&[0; 16]);
    head.extend(words(&[0, DESCENT, ADVANCE, ASCENT, 0, 8, 2, 0, 0]));
    let mut hhea = words(&[1, 0, ASCENT, DESCENT, 0, ADVANCE, 0, 0, 0, 1]);
    hhea.extend(words(&[0, 0, 0, 0, 0, 0, 0, 1]));
    let mut maxp = words(&[1, 0, 2]);
    maxp.extend(words(&[0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0]));
    // one segment, the one that ends the table: no character is mapped
    let cmap = words(&[0, 1, 3, 1, 0, 12, 4, 24, 0, 2, 2, 0, 0, -1, 0, -1, 1, 0]);
    let mut post = words(&[3, 0, 0, 0, -100, 50, 0, 1]);
    post.extend_from_slice(&[0; 16]);
    let tables: [(&[u8; 4], Vec<u8>); 8] = [
        (b"cmap", cmap),
        (b"glyf", vec![0; 4]),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", words(&[ADVANCE, 0, 0])),
        (b"loca", words(&[0, 0, 0])),
        (b"maxp", maxp),
        (b"post", post),
    ];
    let mut out = words(&[1, 0, tables.len() as i16, 128, 3, 0]);
    let mut data: Vec<u8> = Vec::new();
    let begin = out.len() + 16 * tables.len();
    let mut head_at = 0;
    for (tag, mut table) in tables {
        let len = table.len() as u32;
        table.resize(table.len().next_multiple_of(4), 0);
        let at = begin + data.len();
        if tag == b"head" {
            head_at = at;
        }
        out.extend_from_slice(tag);
        for v in [checksum(&table), at as u32, len] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        data.extend(table);
    }
    out.extend(data);
    let rest = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&rest.to_be_bytes());
    out
}

fn checksum(data: &[u8]) -> u32 {
    let word = |c: &[u8]| u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
    let words = data.chunks_exact(4).map(word);
    words.fold(0, u32::wrapping_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_file_is_whole() {
        let file = file();
        assert_eq!(checksum(&file), 0xB1B0_AFBA, "its own checksum fits");
        let tables = usize::from(u16::from_be_bytes([file[4], file[5]]));
        for i in 0..tables {
            let rec = &file[12 + i * 16..28 + i * 16];
            let at = u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]) as usize;
            let len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
            assert!(
                at.is_multiple_of(4) && at + len <= file.len(),
                "{:?}",
                &rec[..4]
            );
            let want = match &rec[..4] {
                b"head" => 54,
                b"hhea" => 36,
                b"maxp" | b"post" => 32,
                b"cmap" => 36,
                b"hmtx" | b"loca" => 6,
                _ => 4,
            };
            assert_eq!(len, want, "{}", String::from_utf8_lossy(&rec[..4]));
        }
    }

    #[test]
    fn words_are_drawn_where_they_stand_and_arabic_ones_from_their_end() {
        let word = |text: &str, from, to| HiddenWord {
            text: text.to_owned(),
            from,
            to,
        };
        let line = HiddenLine {
            words: vec![word("سلام", 0.6, 1.0), word("2.0", 0.0, 0.3)],
            at: (100.0, 200.0),
            size: (200.0, 20.0),
            turn: 0.0,
        };
        let ops = draw(&[line], "H", Affine::IDENTITY);
        let shown: Vec<&str> = ops.lines().filter(|l| l.ends_with("Tj")).collect();
        assert_eq!(shown.len(), 3, "two words and the blank between them");
        // 2.0: three characters of 10 points on 60 points, a fifth of the height above the edge
        assert_eq!(
            shown[0],
            "200.000 Tz 1.0000 0.0000 0.0000 1.0000 100.0000 204.0000 Tm <0032002E0030> Tj"
        );
        assert!(shown[1].ends_with("160.0000 204.0000 Tm <0020> Tj"));
        assert!(shown[2].ends_with("220.0000 204.0000 Tm <0645062706440633> Tj"));
        assert!(ops.starts_with("q BT 3 Tr") && ops.ends_with("ET Q\n"));
    }
}
