//! The colours of a workbook. Excel names most of them by their place in the theme
//! (`<fgColor theme="4" tint="0.6"/>`, `xl/theme/theme1.xml`), some by a place in its old
//! palette (`indexed`), and only a colour of the person's own by its value (`rgb`).

use super::{attr, local, read_zip_entry};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Excel's colours 0–63 (ECMA-376 §18.8.27); 0–7 are 8–15 again.
const PALETTE: [u32; 56] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000,
    0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366,
    0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00,
    0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99,
    0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900,
    0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366,
    0x333399, 0x333333,
];
/// The theme's place of the text colour: the sheet's own, light on dark or dark on light.
const TEXT: usize = 1;

/// The colours of the theme in the order the cells count them.
pub(super) struct Theme(Vec<u32>);

/// `"FFRRGGBB"`/`"RRGGBB"` → 0xRRGGBB (the alpha byte is ignored).
fn parse_rgb(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches('#');
    let hex = t.get(t.len().saturating_sub(6)..)?;
    u32::from_str_radix(hex, 16).ok()
}

impl Theme {
    /// The theme of the workbook; without one no theme colour is known.
    pub(super) fn read(bytes: &[u8]) -> Theme {
        let xml = read_zip_entry(bytes, "xl/theme/theme1.xml").unwrap_or_default();
        let mut reader = Reader::from_reader(&xml[..]);
        let (mut buf, mut inside, mut colors) = (Vec::new(), false, Vec::new());
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                    match local(e.name().as_ref()) {
                        b"clrScheme" => inside = true,
                        b"srgbClr" if inside => {
                            colors.extend(attr(e, b"val").and_then(|v| parse_rgb(&v)));
                        }
                        b"sysClr" if inside => {
                            colors.extend(attr(e, b"lastClr").and_then(|v| parse_rgb(&v)));
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(ref e)) if local(e.name().as_ref()) == b"clrScheme" => break,
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        // the file has dark before light, the cells count light before dark
        if colors.len() >= 4 {
            colors.swap(0, 1);
            colors.swap(2, 3);
        }
        Theme(colors)
    }

    /// The colour an element names.
    pub(super) fn color(&self, e: &BytesStart) -> Option<u32> {
        let number = |key: &[u8]| attr(e, key).and_then(|v| v.parse::<usize>().ok());
        let plain = if let Some(rgb) = attr(e, b"rgb") {
            parse_rgb(&rgb)
        } else if let Some(at) = number(b"theme") {
            self.0.get(at).copied()
        } else {
            let at = number(b"indexed")?;
            PALETTE.get(if at < 8 { at } else { at - 8 }).copied()
        }?;
        let tint = attr(e, b"tint").and_then(|v| v.parse::<f64>().ok());
        Some(tinted(plain, tint.unwrap_or(0.0)))
    }

    /// The colour of text: none for the theme's text colour, which is the sheet's own.
    pub(super) fn ink(&self, e: &BytesStart) -> Option<u32> {
        let untinted = attr(e, b"tint").is_none();
        let own = attr(e, b"theme").and_then(|v| v.parse().ok()) == Some(TEXT);
        if own && untinted {
            return None;
        }
        self.color(e)
    }
}

/// The colour made lighter (`tint` above 0, up to white) or darker (below 0, down to black).
/// Excel changes the lightness (HSL); mixing with white or black does the same to it.
fn tinted(rgb: u32, tint: f64) -> u32 {
    if !tint.is_finite() || tint == 0.0 {
        return rgb;
    }
    let tint = tint.clamp(-1.0, 1.0);
    let part = |shift: u32| {
        let v = f64::from((rgb >> shift) & 0xFF);
        let v = if tint < 0.0 {
            v * (1.0 + tint)
        } else {
            v + (255.0 - v) * tint
        };
        (v.round() as u32) << shift
    };
    part(16) | part(8) | part(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tint_goes_towards_white_or_black() {
        assert_eq!(tinted(0x4472C4, 0.0), 0x4472C4);
        assert_eq!(tinted(0x000000, 1.0), 0xFFFFFF);
        assert_eq!(tinted(0x808080, -0.5), 0x404040);
        assert_eq!(parse_rgb("FF00B050"), Some(0x00B050));
        assert_eq!(parse_rgb("é1"), None);
    }
}
