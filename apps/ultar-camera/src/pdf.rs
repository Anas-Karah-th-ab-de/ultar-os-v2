//! Scanned pages as one PDF file: every page is its JPEG picture, filling an A4 sheet (upright
//! or lying, as the page is) with a small margin, and over it, as text nobody sees, the words
//! that stand on it.

use ultar_office::hidden::HiddenLine;
use ultar_office::pdfout::Pdf;
use ultar_textscan::{words, TextLine};

/// A scanned page as it goes into the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// Width of the picture in pixels.
    pub w: u32,
    /// Height of the picture in pixels.
    pub h: u32,
    /// The picture as JPEG.
    pub jpeg: Vec<u8>,
    /// Whether the JPEG holds brightness only.
    pub gray: bool,
    /// What stands on the picture (`None`: nobody read it yet).
    pub text: Option<Vec<TextLine>>,
}

/// A4 in points (1/72 inch): short and long side.
const A4: (f32, f32) = (595.0, 842.0);
/// Margin around the picture in points.
const MARGIN: f32 = 18.0;

/// The sheet (width, height) and the picture's place on it (x, y, width, height), in points.
fn place(page: &Page) -> ((f32, f32), (f32, f32, f32, f32)) {
    let sheet = if page.w > page.h { (A4.1, A4.0) } else { A4 };
    let room = (sheet.0 - 2.0 * MARGIN, sheet.1 - 2.0 * MARGIN);
    let scale = (room.0 / page.w.max(1) as f32).min(room.1 / page.h.max(1) as f32);
    let (w, h) = (page.w as f32 * scale, page.h as f32 * scale);
    (sheet, ((sheet.0 - w) / 2.0, (sheet.1 - h) / 2.0, w, h))
}

/// The words of `page` where they stand on its sheet.
fn text(page: &Page) -> Vec<HiddenLine> {
    let (sheet, (x, y, w, h)) = place(page);
    let below = sheet.1 - y - h;
    let lines = page.text.iter().flatten();
    let lines = lines.map(|l| words::hidden(l, (page.w, page.h), (w, h)));
    let mut lines: Vec<HiddenLine> = lines.collect();
    for line in &mut lines {
        line.at = (line.at.0 + x, line.at.1 + below);
    }
    lines
}

/// The PDF file of `pages` (at least one; `None` for none, or when a picture is none).
pub fn write(pages: &[Page]) -> Option<Vec<u8>> {
    if pages.is_empty() {
        return None;
    }
    let mut pdf = Pdf::new();
    for page in pages {
        let (sheet, (x, y, w, h)) = place(page);
        let picture = pdf.add_jpeg(&page.jpeg).ok()?;
        let at = pdf.add_page(sheet.0, sheet.1);
        let paper = pdf.page(at)?;
        paper.image(picture, x, y, w, h);
        let text = text(page);
        if !text.is_empty() {
            paper.hidden(&text);
        }
        pdf.settle(at);
    }
    Some(pdf.finish())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::frame::Frame;
    use ultar_office::pdf::PdfDoc;

    fn page(w: u32, h: u32, gray: bool) -> Page {
        let frame = Frame::new(w, h, [200, 60, 30].repeat((w * h) as usize)).unwrap();
        Page {
            w,
            h,
            jpeg: frame.to_jpeg(85, gray).unwrap(),
            gray,
            text: None,
        }
    }

    #[test]
    fn every_page_is_a_sheet_with_its_picture() {
        let pdf = write(&[page(100, 140, false), page(140, 100, true)]).unwrap();
        let raw = String::from_utf8_lossy(&pdf);
        assert!(raw.contains("/DeviceGray") && raw.contains("/DeviceRGB"));
        let doc = PdfDoc::open(pdf).unwrap();
        assert_eq!(doc.pages(), 2);
        assert_eq!(doc.page_size(0), A4, "upright sheet");
        assert_eq!(doc.page_size(1), (A4.1, A4.0), "lying sheet");
        assert!(write(&[]).is_none());
        let broken = Page {
            jpeg: vec![1, 2, 3],
            ..page(10, 10, true)
        };
        assert!(write(&[broken]).is_none(), "no file with a page missing");
    }

    #[test]
    fn the_picture_fills_the_sheet_inside_the_margin() {
        let (sheet, (x, y, w, h)) = place(&page(100, 200, false));
        assert_eq!(sheet, A4);
        assert!((h - (A4.1 - 2.0 * MARGIN)).abs() < 0.01);
        assert!((w - h / 2.0).abs() < 0.01 && x > MARGIN && (y - MARGIN).abs() < 0.01);
    }
}
