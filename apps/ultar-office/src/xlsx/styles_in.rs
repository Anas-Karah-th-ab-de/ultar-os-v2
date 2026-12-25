//! The cell styles of `xl/styles.xml`: number formats, fonts, fills and the `cellXfs` table.

use super::theme::Theme;
use super::{attr, local, read_zip_entry};
use crate::style::{Align, CellStyle};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;

/// The custom number formats of `styles.xml` (id → code). Only those of the cells: the formats
/// for conditional formatting further down (`dxfs`) reuse numbers with another meaning.
fn styles_num_fmts(x: &[u8]) -> HashMap<u32, String> {
    let mut r = Reader::from_reader(x);
    let mut buf = Vec::new();
    let (mut map, mut of_cells) = (HashMap::new(), false);
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if local(e.name().as_ref()) == b"numFmts" => of_cells = true,
            Ok(Event::End(ref e)) if local(e.name().as_ref()) == b"numFmts" => break,
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if of_cells && local(e.name().as_ref()) == b"numFmt" =>
            {
                if let (Some(id), Some(code)) = (
                    attr(e, b"numFmtId").and_then(|v| v.parse().ok()),
                    attr(e, b"formatCode"),
                ) {
                    map.insert(id, code);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

/// Whether a switch like `<b/>` is on: without a value it is, `val="0"` turns it off.
fn set(e: &BytesStart) -> bool {
    !matches!(attr(e, b"val").as_deref(), Some("0") | Some("false"))
}

/// The fonts of `styles.xml`: (bold, italic, text colour 0xRRGGBB).
fn styles_fonts(x: &[u8], theme: &Theme) -> Vec<(bool, bool, Option<u32>)> {
    let mut r = Reader::from_reader(x);
    let mut buf = Vec::new();
    let mut fonts: Vec<(bool, bool, Option<u32>)> = vec![(false, false, None)];
    let mut in_fonts = false;
    let mut cur = fonts[0];
    let mut fresh = true;
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match local(e.name().as_ref()) {
                b"fonts" => {
                    in_fonts = true;
                    fonts.clear();
                }
                b"font" if in_fonts => {
                    cur = (false, false, None);
                    fresh = true;
                }
                b"b" if in_fonts => cur.0 = set(e),
                b"i" if in_fonts => cur.1 = set(e),
                b"color" if in_fonts => cur.2 = theme.ink(e),
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match local(e.name().as_ref()) {
                b"font" if in_fonts => {
                    fonts.push(cur);
                    cur = (false, false, None);
                    fresh = false;
                }
                b"b" if in_fonts => cur.0 = set(e),
                b"i" if in_fonts => cur.1 = set(e),
                b"color" if in_fonts => cur.2 = theme.ink(e),
                _ => {}
            },
            Ok(Event::End(ref e)) => match local(e.name().as_ref()) {
                b"font" if in_fonts && fresh => fonts.push(cur),
                b"fonts" => break,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    if fonts.is_empty() {
        fonts.push((false, false, None));
    }
    fonts
}

/// The solid fills of `styles.xml` (index → 0xRRGGBB; 0 = none, 1 = gray125 placeholder).
fn styles_fills(x: &[u8], theme: &Theme) -> Vec<Option<u32>> {
    let mut r = Reader::from_reader(x);
    let mut buf = Vec::new();
    let mut fills: Vec<Option<u32>> = vec![];
    let mut in_fills = false;
    let mut cur: Option<u32> = None;
    let mut fresh = true;
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match local(e.name().as_ref()) {
                b"fills" => {
                    in_fills = true;
                    fills.clear();
                }
                b"fill" if in_fills => {
                    cur = None;
                    fresh = true;
                }
                // a solid fill shows the front colour; the back one is only what LibreOffice
                // and older files write besides
                b"fgColor" if in_fills => cur = theme.color(e).or(cur),
                b"bgColor" if in_fills => cur = cur.or_else(|| theme.color(e)),
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match local(e.name().as_ref()) {
                b"fill" if in_fills => {
                    fills.push(cur);
                    cur = None;
                    fresh = false;
                }
                // a solid fill shows the front colour; the back one is only what LibreOffice
                // and older files write besides
                b"fgColor" if in_fills => cur = theme.color(e).or(cur),
                b"bgColor" if in_fills => cur = cur.or_else(|| theme.color(e)),
                _ => {}
            },
            Ok(Event::End(ref e)) => match local(e.name().as_ref()) {
                b"fill" if in_fills && fresh => fills.push(cur),
                b"fills" => break,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    fills.resize(fills.len().max(2), None);
    fills
}

/// The format code of a (possibly built-in) number format id; empty for "General".
fn num_fmt_code(id: u32, custom: &HashMap<u32, String>) -> String {
    match custom.get(&id) {
        Some(code) if code == "General" => return String::new(),
        Some(code) => return code.clone(),
        None => {}
    }
    match id {
        1 => "0".into(),
        2 => "0.00".into(),
        3 => "#,##0".into(),
        4 => "#,##0.00".into(),
        9 => "0%".into(),
        10 => "0.00%".into(),
        11 => "0.00E+00".into(),
        12 => "# ?/?".into(),
        13 => "# ??/??".into(),
        14 => "dd.mm.yyyy".into(),
        15 => "d-mmm-yy".into(),
        16 => "d-mmm".into(),
        17 => "mmm-yy".into(),
        18 => "h:mm AM/PM".into(),
        19 => "h:mm:ss AM/PM".into(),
        20 => "h:mm".into(),
        21 => "h:mm:ss".into(),
        22 => "dd.mm.yyyy h:mm".into(),
        // the symbol of the currency is the reader's: the amount without one
        5 | 6 | 37 | 38 | 41 | 42 => "#,##0".into(),
        7 | 8 | 39 | 40 | 43 | 44 => "#,##0.00".into(),
        45 => "mm:ss".into(),
        46 => "[h]:mm:ss".into(),
        47 => "mm:ss.0".into(),
        48 => "0.0E+0".into(),
        49 => "@".into(),
        _ => String::new(),
    }
}

/// One `<xf>` of `cellXfs`: number format, font and fill resolved from the tables.
fn xf_style(
    e: &BytesStart,
    num_fmts: &HashMap<u32, String>,
    fonts: &[(bool, bool, Option<u32>)],
    fills: &[Option<u32>],
) -> CellStyle {
    let mut cur = CellStyle::default();
    let fid = attr(e, b"numFmtId")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    cur.num_fmt = num_fmt_code(fid, num_fmts);
    if let Some(i) = attr(e, b"fontId").and_then(|v| v.parse::<usize>().ok()) {
        if let Some(&(b, it, c)) = fonts.get(i) {
            cur.bold = b;
            cur.italic = it;
            cur.color = c;
        }
    }
    if let Some(i) = attr(e, b"fillId").and_then(|v| v.parse::<usize>().ok()) {
        cur.fill = fills.get(i).copied().flatten();
    }
    cur
}

/// The `<alignment>` of an `<xf>`.
fn set_alignment(e: &BytesStart, cur: &mut CellStyle) {
    cur.align = match attr(e, b"horizontal").as_deref() {
        Some("center") => Align::Center,
        Some("right") => Align::End,
        Some("left") => Align::Start,
        _ => Align::General,
    };
    cur.wrap = matches!(attr(e, b"wrapText").as_deref(), Some("1") | Some("true"));
}

/// The cell styles at their `cellXf` index, resolved from the tables above.
fn styles_cell_xfs(
    x: &[u8],
    num_fmts: &HashMap<u32, String>,
    fonts: &[(bool, bool, Option<u32>)],
    fills: &[Option<u32>],
) -> Vec<CellStyle> {
    let mut r = Reader::from_reader(x);
    let mut buf = Vec::new();
    let mut out = vec![CellStyle::default()];
    let mut in_cellxfs = false;
    let (mut cur, mut fresh) = (CellStyle::default(), true);
    loop {
        let ev = r.read_event_into(&mut buf);
        match ev {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match local(e.name().as_ref()) {
                b"cellXfs" => {
                    in_cellxfs = true;
                    out.clear();
                }
                b"xf" if in_cellxfs => {
                    cur = xf_style(e, num_fmts, fonts, fills);
                    fresh = true;
                    if matches!(ev, Ok(Event::Empty(_))) {
                        out.push(std::mem::take(&mut cur));
                        fresh = false;
                    }
                }
                b"alignment" if in_cellxfs => set_alignment(e, &mut cur),
                _ => {}
            },
            Ok(Event::End(ref e)) => match local(e.name().as_ref()) {
                b"xf" if in_cellxfs && fresh => out.push(std::mem::take(&mut cur)),
                b"cellXfs" => break,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    if out.is_empty() {
        out.push(CellStyle::default());
    }
    out
}

/// Alle Zellformatstile einer Datei (Index = `s`-Attribut der Zellen).
pub(super) fn read_styles(bytes: &[u8]) -> Vec<CellStyle> {
    let Ok(x) = read_zip_entry(bytes, "xl/styles.xml") else {
        return vec![CellStyle::default()];
    };
    let num_fmts = styles_num_fmts(&x);
    let theme = Theme::read(bytes);
    let fonts = styles_fonts(&x, &theme);
    let fills = styles_fills(&x, &theme);
    styles_cell_xfs(&x, &num_fmts, &fonts, &fills)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A conditional format brings a number format of its own, often under a number the cells
    /// use as well: their dates stay dates. "General" is no format.
    #[test]
    fn formats_of_conditions_are_none_of_the_cells() {
        let own = r#"<numFmts><numFmt numFmtId="164" formatCode="General"/></numFmts>"#;
        let foreign = r#"<dxfs><dxf><numFmt numFmtId="14" formatCode="0.0"/></dxf></dxfs>"#;
        for (first, wanted) in [(own, 1), ("", 0)] {
            let xml = format!("<styleSheet>{first}{foreign}</styleSheet>");
            let map = styles_num_fmts(xml.as_bytes());
            assert_eq!(map.len(), wanted, "{map:?}");
            assert_eq!(num_fmt_code(14, &map), "dd.mm.yyyy");
            assert_eq!(num_fmt_code(164, &map), "");
        }
    }
}
