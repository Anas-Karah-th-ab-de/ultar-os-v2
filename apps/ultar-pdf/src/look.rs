//! The look of a filled-in text field: its text shaped with the system's fonts (every script,
//! Arabic joined and in its order) and written as filled glyph outlines. The PDF needs no
//! embedded font for it, and every viewer shows the value as the reader drew it; the value
//! itself is stored as text (`/V`), so copying and other programs read it.

use std::fmt::Write as _;
use ultar_i18n::bidi::first_strong_direction;
use ultar_ui::text::{GlyphPath, Overflow, TextAlign, TextEngine, TextStyle};
use ultar_ui::{Direction, Lang};

/// Inner margin of the field's box in points.
const PAD: f32 = 2.0;
/// Largest and smallest letter size in points.
const MAX_SIZE: f32 = 12.0;
const MIN_SIZE: f32 = 6.0;

/// Content stream operators that draw `text` in a box of `size` (points, origin at its lower
/// left): one line centred in the height, or lines from the top for a multi-line field.
pub fn look(engine: &mut TextEngine, text: &str, size: (f32, f32), multiline: bool) -> Vec<u8> {
    let (w, h) = size;
    let letters = if multiline {
        10.0
    } else {
        ((h - 2.0 * PAD) * 0.72).clamp(MIN_SIZE, MAX_SIZE)
    };
    let rtl = first_strong_direction(text) == Some(Direction::Rtl);
    let lang = if rtl { Lang::Ar } else { Lang::En };
    let mut style = TextStyle::new(letters, lang);
    style.direction = if rtl { Direction::Rtl } else { Direction::Ltr };
    let wrap = (w - 2.0 * PAD).max(1.0);
    let layout = if multiline {
        engine.layout(text, &style.with_overflow(Overflow::Wrap), Some(wrap))
    } else {
        engine.layout(text, &style, None)
    };
    let top = if multiline {
        h - PAD
    } else {
        (h + layout.height) / 2.0
    };
    let mut path = Path::default();
    for line in &layout.lines {
        let x0 = PAD + layout.line_offset(line, wrap, TextAlign::Start);
        let baseline = top - line.baseline;
        if baseline < -letters {
            break;
        }
        for g in layout.glyphs.get(line.glyphs.clone()).unwrap_or(&[]) {
            path.origin = (x0 + g.x + g.dx, baseline - g.dy);
            engine.glyph_outline(g.font, g.id, layout.size, &mut path);
        }
    }
    let mut out = String::from("0 g\n");
    if !path.ops.is_empty() {
        out.push_str(&path.ops);
        out.push_str("f\n");
    }
    out.into_bytes()
}

/// Content stream operators for a signature field of `size` (points): a line of its own per
/// entry of `lines`, the first one larger, as large as they fit, and a thin rule under them.
pub fn signature(engine: &mut TextEngine, lines: &[&str], size: (f32, f32)) -> Vec<u8> {
    /// How much larger the first line is, and the height of a line in letters.
    const FIRST: f32 = 1.5;
    const LINE: f32 = 1.35;
    /// The smallest letters: what does not fit then is cut off by the field's box.
    const LEAST: f32 = 2.0;
    let (w, h) = (size.0 - 2.0 * PAD, size.1 - 2.0 * PAD);
    let lines: Vec<&str> = lines.iter().copied().filter(|l| !l.is_empty()).collect();
    if lines.is_empty() || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let total = FIRST + (lines.len() - 1) as f32;
    let mut letters = (h / (total * LINE)).min(MAX_SIZE);
    let style = |text: &str, i: usize, letters: f32| {
        let rtl = first_strong_direction(text) == Some(Direction::Rtl);
        let lang = if rtl { Lang::Ar } else { Lang::En };
        let mut style = TextStyle::new(letters * if i == 0 { FIRST } else { 1.0 }, lang);
        style.direction = if rtl { Direction::Rtl } else { Direction::Ltr };
        style
    };
    for (i, text) in lines.iter().enumerate() {
        let wide = engine.layout(text, &style(text, i, letters), None).width;
        if wide > w {
            letters *= w / wide;
        }
    }
    let letters = letters.max(LEAST);
    let mut top = size.1 - (size.1 - total * LINE * letters).max(0.0) / 2.0;
    let mut path = Path::default();
    for (i, text) in lines.iter().enumerate() {
        let layout = engine.layout(text, &style(text, i, letters), None);
        for line in &layout.lines {
            let x0 = PAD + layout.line_offset(line, w, TextAlign::Start);
            for g in layout.glyphs.get(line.glyphs.clone()).unwrap_or(&[]) {
                path.origin = (x0 + g.x + g.dx, top - line.baseline - g.dy);
                engine.glyph_outline(g.font, g.id, layout.size, &mut path);
            }
        }
        top -= letters * LINE * if i == 0 { FIRST } else { 1.0 };
    }
    let rule = format!("0.6 g {} 0.5 {} 0.5 re f\n", n(PAD), n(w));
    format!("0 g\n{}f\n{rule}", path.ops).into_bytes()
}

/// Glyph outlines as path operators (quadratic curves raised to cubic ones).
#[derive(Default)]
struct Path {
    ops: String,
    /// The glyph's pen position on the page (points).
    origin: (f32, f32),
    last: (f32, f32),
}

impl Path {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin.0 + x, self.origin.1 + y)
    }
}

fn n(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

impl GlyphPath for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        let _ = writeln!(self.ops, "{} {} m", n(p.0), n(p.1));
        self.last = p;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        let _ = writeln!(self.ops, "{} {} l", n(p.0), n(p.1));
        self.last = p;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (q, p, s) = (self.at(x1, y1), self.at(x, y), self.last);
        let c1 = (s.0 + 2.0 / 3.0 * (q.0 - s.0), s.1 + 2.0 / 3.0 * (q.1 - s.1));
        let c2 = (p.0 + 2.0 / 3.0 * (q.0 - p.0), p.1 + 2.0 / 3.0 * (q.1 - p.1));
        let _ = writeln!(
            self.ops,
            "{} {} {} {} {} {} c",
            n(c1.0),
            n(c1.1),
            n(c2.0),
            n(c2.1),
            n(p.0),
            n(p.1)
        );
        self.last = p;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        let _ = writeln!(
            self.ops,
            "{} {} {} {} {} {} c",
            n(a.0),
            n(a.1),
            n(b.0),
            n(b.1),
            n(p.0),
            n(p.1)
        );
        self.last = p;
    }

    fn close(&mut self) {
        self.ops.push_str("h\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_becomes_filled_outlines_inside_its_box() {
        let Ok(mut engine) = TextEngine::new() else {
            return;
        };
        let ops = String::from_utf8(look(&mut engine, "Anas أنس", (120.0, 20.0), false))
            .unwrap_or_default();
        assert!(
            ops.starts_with("0 g\n") && ops.trim_end().ends_with('f'),
            "{ops}"
        );
        assert!(ops.lines().filter(|l| l.ends_with(" m")).count() >= 6);
        for line in ops.lines().filter(|l| l.ends_with(" m")) {
            let xy: Vec<f32> = line
                .split(' ')
                .take(2)
                .filter_map(|v| v.parse().ok())
                .collect();
            assert!(
                xy[0] > 0.0 && xy[0] < 120.0 && xy[1] > 0.0 && xy[1] < 20.0,
                "{line}"
            );
        }
        let empty = look(&mut engine, "", (50.0, 20.0), false);
        assert_eq!(empty, b"0 g\n".to_vec());
    }
}
