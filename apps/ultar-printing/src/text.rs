//! A plain text as pages: A4, every line of the text a paragraph with its own direction,
//! long ones wrapped, in the fixed-width face the editor shows; the document's name above,
//! the page below. A page is packed as soon as it is full, so a long text needs little
//! memory.

use crate::ink::Ink;
use std::io;
use ultar_i18n::{bidi, Lang};
use ultar_ui::text::{FontRole, Overflow, TextAlign, TextEngine, TextStyle};

/// A4 in points.
pub const A4: (f32, f32) = (595.0, 842.0);
/// Most pages of a text (a print of more is a mistake, and nobody could stop it).
pub const MAX_PAGES: usize = 2_000;

/// Paper kept free on all sides (2 cm).
const MARGIN: f32 = 56.7;
const SIZE: f32 = 9.5;
/// Size of the name above and the page below the text.
const SMALL: f32 = 8.0;
const LINE: f32 = 1.3;
/// Spaces a tab stands for.
const TAB: &str = "    ";
const INK: [u8; 3] = [0x1B, 0x1B, 0x1B];
const PALE: [u8; 3] = [0x66, 0x66, 0x66];

fn style(size: f32, role: FontRole, lang: Lang) -> TextStyle {
    TextStyle {
        line_height: LINE,
        ..TextStyle::new(size, lang)
            .with_role(role)
            .with_overflow(Overflow::Wrap)
    }
}

struct Writer {
    ink: Ink,
    engine: TextEngine,
    lang: Lang,
    title: String,
    page: usize,
    /// Where the next line starts, from the top of the page.
    y: f32,
}

impl Writer {
    /// One small line at the start edge (the name) or the end edge (the page).
    fn small(&mut self, text: &str, y: f32, align: TextAlign) {
        let width = A4.0 - 2.0 * MARGIN;
        let style = style(SMALL, FontRole::Text, self.lang).with_overflow(Overflow::Ellipsis);
        let layout = self.engine.layout(text, &style, Some(width));
        if let Some(line) = layout.lines.first() {
            let x = MARGIN + layout.line_offset(line, width, align);
            let at = (x, y + line.baseline);
            self.ink.line(self.page, (&layout, line), at, PALE, 0.0);
        }
    }

    fn open_page(&mut self) {
        self.page = self.ink.add_page(A4);
        self.y = MARGIN;
        let (title, number) = (self.title.clone(), (self.page + 1).to_string());
        self.small(&title, MARGIN / 2.0, TextAlign::Start);
        self.small(&number, A4.1 - MARGIN / 2.0 - SMALL * LINE, TextAlign::End);
    }

    /// One line of the text, wrapped; `false`: the text has too many pages.
    fn paragraph(&mut self, text: &str) -> bool {
        let width = A4.0 - 2.0 * MARGIN;
        let mut style = style(SIZE, FontRole::Mono, self.lang);
        style.direction = bidi::direction_of(text, self.lang.direction());
        let text = text.replace('\t', TAB);
        let layout = self.engine.layout(&text, &style, Some(width));
        for line in &layout.lines {
            if self.y + line.height > A4.1 - MARGIN {
                self.ink.pdf.settle(self.page);
                if self.page + 1 >= MAX_PAGES {
                    return false;
                }
                self.open_page();
            }
            let x = MARGIN + layout.line_offset(line, width, TextAlign::Start);
            let at = (x, self.y + line.baseline - line.top);
            self.ink.line(self.page, (&layout, line), at, INK, 0.0);
            self.y += line.height;
        }
        true
    }
}

/// `text` as a PDF called `title`, in the reading direction of `lang` where a line has none
/// of its own.
pub fn pdf(text: &str, title: &str, lang: Lang) -> io::Result<Vec<u8>> {
    let engine = TextEngine::new().map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
    let mut w = Writer {
        ink: Ink::new(title),
        engine,
        lang,
        title: title.to_owned(),
        page: 0,
        y: 0.0,
    };
    w.open_page();
    // the last line break ends the last line, it does not start another one
    for line in text.lines() {
        if !w.paragraph(line) {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
    }
    Ok(w.ink.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_office::pdf::PdfDoc;

    fn read(bytes: Vec<u8>) -> PdfDoc {
        PdfDoc::open(bytes).expect("a readable PDF")
    }

    /// The text of a page without its spaces (how a viewer spaces glyphs is its own matter).
    fn words(doc: &PdfDoc, page: usize) -> String {
        doc.page_text(page).split_whitespace().collect()
    }

    #[test]
    fn a_text_comes_out_with_its_name_its_pages_and_every_line() {
        let text: String = (1..=130).map(|n| format!("row{n:03}\tend\n")).collect();
        let doc = read(pdf(&text, "notes.txt", Lang::En).expect("a PDF"));
        assert_eq!(doc.pages(), 3);
        assert_eq!(doc.page_size(0), A4);
        let all: String = (0..3).map(|p| words(&doc, p)).collect();
        for n in 1..=130 {
            assert!(all.contains(&format!("row{n:03}end")), "row {n}");
        }
        for p in 0..3 {
            assert!(words(&doc, p).contains("notes.txt"), "the name on page {p}");
            assert!(words(&doc, p).contains(&(p + 1).to_string()));
        }
    }

    #[test]
    fn long_lines_wrap_and_each_line_has_its_own_direction() {
        let long = "word ".repeat(60);
        let text = format!("{long}\nهذا سطر عربي\n\nshort");
        let doc = read(pdf(&text, "x", Lang::En).expect("a PDF"));
        assert_eq!(doc.pages(), 1);
        let lines = doc.page_lines(0);
        let right = lines.iter().map(|l| l.x1).fold(0.0, f32::max); // physical
        assert!(right <= A4.0 - MARGIN + 1.0, "nothing beyond the margin");
        assert!(words(&doc, 0).matches("word").count() == 60);
        // the Arabic line ends at the margin of the start of its reading
        let arabic = lines
            .iter()
            .find(|l| l.text.chars().any(ultar_i18n::bidi::is_rtl_char))
            .expect("the Arabic line");
        assert!((arabic.x1 - (A4.0 - MARGIN)).abs() < 3.0);
        assert!(arabic.x0 > A4.0 / 2.0);
    }

    #[test]
    fn a_text_without_end_is_refused_not_printed() {
        let text = "x\n".repeat(MAX_PAGES * 70);
        let error = pdf(&text, "endless", Lang::En).expect_err("too long");
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(read(pdf("", "empty", Lang::En).expect("a PDF")).pages(), 1);
    }
}
