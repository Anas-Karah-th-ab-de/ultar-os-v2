//! The chosen pages of a PDF as PWG raster, for a printer that does not take PDF: drawn at a
//! resolution it takes, in colour or gray, the backs of the sheets the way round it wants
//! them (PWG 5102.4 §4.3.2.4, `pwg-raster-document-sheet-back`).

use std::io::{self, Write};
use ultar_bus::messages::print::{Printer, SheetBack};
use ultar_office::pdf::PdfDoc;
use ultar_office::pwg::{self, Sides, Turn};

/// What is drawn of a document, and how.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Drawing {
    /// The pages, counted from 1, first and last of each part (empty: all).
    pub parts: Vec<(u32, u32)>,
    /// Colour or gray.
    pub color: bool,
    /// The sides of the paper.
    pub sides: Sides,
}

/// The resolution a page is drawn at for `printer`: 300 dpi when it takes it, else the
/// lowest it takes above that, else its highest.
pub fn dpi(printer: &Printer) -> u32 {
    let r = &printer.resolutions;
    if r.is_empty() || r.contains(&300) {
        return 300;
    }
    r.iter()
        .copied()
        .find(|d| *d > 300)
        .or_else(|| r.last().copied())
        .unwrap_or(300)
}

/// Which way round the back of a sheet is written for a printer that wants it as `want`.
pub fn back(want: SheetBack, sides: Sides) -> Turn {
    let turned = |across, along| Turn { across, along };
    match (want, sides) {
        (_, Sides::One) | (SheetBack::Normal, _) => Turn::default(),
        (SheetBack::Flipped, Sides::LongEdge) => turned(false, true),
        (SheetBack::Flipped, Sides::ShortEdge) => turned(true, false),
        (SheetBack::Rotated, Sides::LongEdge) => turned(true, true),
        (SheetBack::ManualTumble, Sides::ShortEdge) => turned(true, true),
        (SheetBack::Rotated | SheetBack::ManualTumble, _) => Turn::default(),
    }
}

/// The pages of `total` that `parts` name, counted from 0.
fn pages(parts: &[(u32, u32)], total: usize) -> Vec<usize> {
    if parts.is_empty() {
        return (0..total).collect();
    }
    parts
        .iter()
        .flat_map(|(first, last)| *first as usize..=*last as usize)
        .filter(|n| (1..=total).contains(n))
        .map(|n| n - 1)
        .collect()
}

/// Writes the document (opened with `password`) as PWG raster for `printer`.
pub fn write(
    bytes: Vec<u8>,
    password: Option<&str>,
    printer: &Printer,
    drawing: &Drawing,
    out: &mut dyn Write,
) -> io::Result<()> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let doc =
        PdfDoc::open_with_password_kind(bytes, password.unwrap_or("")).map_err(|_| bad())?;
    let chosen = pages(&drawing.parts, doc.pages());
    let dpi = dpi(printer);
    out.write_all(pwg::SYNC)?;
    for (nth, i) in chosen.iter().copied().enumerate() {
        let (pw, ph) = doc.page_size(i);
        let (w, h, pixels) = doc.render_print(i, dpi, drawing.color).ok_or_else(bad)?;
        let page = pwg::Page {
            dpi: (w as f32 * 72.0 / pw.max(1.0)).round() as u32,
            pixels: (w, h),
            size_pt: (pw.round() as u32, ph.round() as u32),
            color: drawing.color,
            total: chosen.len() as u32,
            sides: drawing.sides,
            turn: if nth % 2 == 1 {
                back(printer.sheet_back, drawing.sides)
            } else {
                Turn::default()
            },
        };
        pwg::write_page(out, &page, &pixels)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resolution_is_300_dpi_where_possible() {
        let with = |r: &[u32]| Printer {
            resolutions: r.to_vec(),
            ..Printer::default()
        };
        assert_eq!(dpi(&with(&[])), 300);
        assert_eq!(dpi(&with(&[150, 300, 600])), 300);
        assert_eq!(dpi(&with(&[600, 1200])), 600);
        assert_eq!(dpi(&with(&[150, 200])), 200);
    }

    #[test]
    fn backs_are_turned_as_pwg_5102_4_says() {
        let t = |across, along| Turn { across, along };
        let both = |want| {
            (
                back(want, Sides::LongEdge),
                back(want, Sides::ShortEdge),
                back(want, Sides::One),
            )
        };
        let as_is = t(false, false);
        assert_eq!(both(SheetBack::Normal), (as_is, as_is, as_is));
        assert_eq!(
            both(SheetBack::Flipped),
            (t(false, true), t(true, false), as_is)
        );
        assert_eq!(both(SheetBack::Rotated), (t(true, true), as_is, as_is));
        assert_eq!(both(SheetBack::ManualTumble), (as_is, t(true, true), as_is));
    }

    #[test]
    fn only_the_chosen_pages_are_drawn() {
        assert_eq!(pages(&[], 3), [0, 1, 2]);
        assert_eq!(pages(&[(1, 2), (4, 4)], 5), [0, 1, 3]);
        assert_eq!(pages(&[(2, 9)], 3), [1, 2]);
    }
}
