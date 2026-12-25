//! Shaped text on the pages of a PDF: every glyph with its number in the font it was shaped
//! with (`ultar_office::pdfout`), so Arabic keeps its joining and its order. The fonts are
//! embedded; the text can be copied and searched.

use std::collections::HashMap;
use ultar_office::pdfout::{Page, Pdf};
use ultar_ui::text::{FontId, Line, TextLayout};

/// The letters each glyph of `line` stands for, as a viewer copies and searches them. One
/// glyph may be several letters (a ligature: fi, lam-alef), several glyphs one cluster (a
/// letter with its marks).
fn copied(layout: &TextLayout, line: &Line) -> Vec<String> {
    let glyphs = &layout.glyphs[line.glyphs.clone()];
    let mut starts: Vec<usize> = glyphs.iter().map(|g| g.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let mut out = vec![String::new(); glyphs.len()];
    for (i, &start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(line.bytes.end);
        let text = layout.text.get(start..end.max(start)).unwrap_or("");
        // the space a line broke at has no glyph: it belongs to no letter before it
        let shown = text.trim_end();
        let text = if shown.is_empty() { text } else { shown };
        let mut mine: Vec<usize> = (0..glyphs.len())
            .filter(|n| glyphs[*n].cluster as usize == start)
            .collect();
        if mine.first().is_some_and(|n| glyphs[*n].rtl) {
            mine.reverse(); // from the first letter to the last
        }
        if let [one] = mine[..] {
            out[one] = text.to_owned();
            continue;
        }
        let mut letters = text.chars();
        for n in mine {
            out[n] = letters.next().map(String::from).unwrap_or_default();
        }
    }
    out
}

/// A PDF that takes laid-out text.
pub struct Ink {
    /// The document under construction.
    pub pdf: Pdf,
    fonts: HashMap<FontId, usize>,
}

impl Ink {
    /// An empty document called `title`.
    pub fn new(title: &str) -> Ink {
        let mut pdf = Pdf::new();
        pdf.set_title(title);
        Ink {
            pdf,
            fonts: HashMap::new(),
        }
    }

    /// Starts a white page of `size` points; returns its number.
    pub fn add_page(&mut self, size: (f32, f32)) -> usize {
        self.pdf.add_page(size.0, size.1)
    }

    /// Page number `page`.
    pub fn page(&mut self, page: usize) -> Option<&mut Page> {
        self.pdf.page(page)
    }

    fn font(&mut self, id: FontId) -> Option<usize> {
        if let Some(&i) = self.fonts.get(&id) {
            return Some(i);
        }
        let i = self.pdf.add_font(id.file_name(), id.bytes()).ok()?;
        self.fonts.insert(id, i);
        Some(i)
    }

    /// Draws `line` of `layout` with its start at `at.0` and its baseline at `at.1` (points
    /// from the top of the page); `slant`: 0 is upright, 0.2 as italic.
    pub fn line(
        &mut self,
        page: usize,
        (layout, line): (&TextLayout, &Line),
        at: (f32, f32),
        rgb: [u8; 3],
        slant: f32,
    ) {
        let glyphs = &layout.glyphs[line.glyphs.clone()];
        for (g, text) in glyphs.iter().zip(copied(layout, line)) {
            let Some(font) = self.font(g.font) else {
                continue;
            };
            let place = (at.0 + g.x + g.dx, at.1 + g.dy);
            self.pdf
                .glyph(page, font, g.id, layout.size, place, slant, rgb, &text);
        }
    }

    /// The finished file.
    pub fn finish(self) -> Vec<u8> {
        self.pdf.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::{bidi, Lang};
    use ultar_office::pdf::PdfDoc;
    use ultar_ui::text::{TextEngine, TextStyle};

    /// `text` drawn on a page and read back.
    fn back(text: &str) -> String {
        let mut engine = TextEngine::new().expect("fonts");
        let mut style = TextStyle::new(12.0, Lang::En);
        style.direction = bidi::direction_of(text, style.direction);
        let layout = engine.layout(text, &style, None);
        let mut ink = Ink::new("t");
        let page = ink.add_page((400.0, 100.0));
        ink.line(page, (&layout, &layout.lines[0]), (10.0, 50.0), [0; 3], 0.0);
        let doc = PdfDoc::open(ink.finish()).expect("a PDF");
        doc.page_text(0).trim().to_owned()
    }

    #[test]
    fn every_letter_can_be_copied_ligatures_and_marks_included() {
        for text in ["first office flow", "السلام عليكم", "لا إله", "كِتَاب"]
        {
            let got = back(text);
            let letters = |s: &str| {
                let mut l: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
                l.sort_unstable();
                l
            };
            assert_eq!(letters(&got), letters(text), "{text}: {got}");
        }
        assert_eq!(back("first office flow"), "first office flow");
        assert_eq!(back("السلام عليكم"), "السلام عليكم");
    }
}
