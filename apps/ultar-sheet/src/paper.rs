//! A sheet on paper (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): the used part of
//! the shown sheet with its column widths, row heights, colours and number formats. It stands
//! upright, or lies when it is wider; a little too wide it is made smaller; wider still it
//! goes on beside itself on further pages. Frozen rows and columns come back on every page.
//! A right-to-left sheet starts at the right edge.

use crate::book::{Book, Shown};
use crate::file::Format;
use crate::frame::{col_points, row_points};
use std::io;
use ultar_i18n::{Direction, Lang};
use ultar_office::numfmt::Names;
use ultar_office::sheet::{Sheet, Workbook};
use ultar_office::sheet_refs::{MAX_COLS, MAX_ROWS};
use ultar_office::style::{Align, CellStyle};
use ultar_printing::ink::Ink;
use ultar_printing::text::{A4, MAX_PAGES};
use ultar_ui::text::{FontRole, Overflow, TextEngine, TextStyle, Weight};
use ultar_ui::tokens::typography;

/// Paper kept free on all sides.
const MARGIN: f32 = 36.0;
/// Points on paper for one point of the window.
const SCREEN: f32 = 0.75;
/// The smallest a sheet is made so that it fits one page across.
const SMALLEST: f32 = 0.6;
/// Space between a cell's edge and its text, in points of the window.
const PAD: f32 = 5.0;
const LINE: f32 = 1.25;
const SMALL: f32 = 8.0;

const INK: [u8; 3] = [0x1B, 0x1B, 0x1B];
const PALE: [u8; 3] = [0x66, 0x66, 0x66];
const GRID: [u8; 3] = [0xBF, 0xBF, 0xBF];
const WRONG: [u8; 3] = [0xC6, 0x28, 0x28];
const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];

/// What is printed, taken out of the window (it is laid out on another thread).
#[derive(Clone)]
pub struct Printed {
    /// The workbook (formulas are worked out again).
    pub wb: Workbook,
    /// The sheet that is shown.
    pub active: usize,
    /// Month and weekday names for number formats.
    pub names: Names,
    /// The workbook's name.
    pub title: String,
    /// The window's language.
    pub lang: Lang,
}

/// How a sheet is cut into pages.
#[derive(Debug, Clone, PartialEq)]
struct Cut {
    page: (f32, f32),
    /// Points on paper for one point of the window.
    scale: f32,
    /// The columns of each page across, the rows of each page down.
    across: Vec<Vec<u32>>,
    down: Vec<Vec<u32>>,
}

/// Fills pages of `room` with `sizes` in their order; the first `frozen` come back on every
/// page when they leave at least half of it. One that is larger than a page has its own.
fn split(sizes: &[f32], frozen: usize, room: f32) -> Vec<Vec<u32>> {
    let frozen = frozen.min(sizes.len());
    let kept: f32 = sizes.iter().take(frozen).sum();
    let frozen = if kept <= room / 2.0 { frozen } else { 0 };
    let kept = if frozen == 0 { 0.0 } else { kept };
    let head: Vec<u32> = (0..frozen as u32).collect();
    let mut pages = Vec::new();
    let (mut page, mut used) = (head.clone(), kept);
    for (i, size) in sizes.iter().enumerate().skip(frozen) {
        if page.len() > head.len() && used + size > room {
            pages.push(std::mem::replace(&mut page, head.clone()));
            used = kept;
        }
        page.push(i as u32);
        used += size;
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// Cuts the used part of `sheet` into pages; `None` when nothing stands in it.
fn cut(sheet: &Sheet) -> Option<Cut> {
    let (rows, cols) = sheet.extent();
    if rows == 0 || cols == 0 {
        return None;
    }
    let widths: Vec<f32> = (0..cols).map(|c| col_points(sheet, c) * SCREEN).collect();
    let heights = (0..rows).map(|r| row_points(sheet, r, false) * SCREEN);
    let all: f32 = widths.iter().sum();
    let lying = (A4.1, A4.0);
    let room = |page: (f32, f32)| page.0 - 2.0 * MARGIN;
    let (page, scale) = if all <= room(A4) {
        (A4, 1.0)
    } else if all * SMALLEST <= room(lying) {
        (lying, (room(lying) / all).min(1.0))
    } else {
        (lying, 1.0)
    };
    // the name above and the page below stand in the margin
    let tall = (page.1 - 2.0 * MARGIN) / scale;
    // a little more room: the sum of the scaled widths may be a hair wider than the page
    let wide = room(page) / scale + 0.01;
    let heights: Vec<f32> = heights.collect();
    Some(Cut {
        page,
        scale: scale * SCREEN,
        across: split(&widths, sheet.frozen_cols as usize, wide),
        down: split(&heights, sheet.frozen_rows as usize, tall),
    })
}

fn rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// Black or white, whichever reads better on `fill`.
fn ink_on(fill: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = fill.map(f32::from);
    if 0.299 * r + 0.587 * g + 0.114 * b > 140.0 {
        INK
    } else {
        WHITE
    }
}

/// The box of a cell on its page.
#[derive(Clone, Copy)]
struct Spot {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct Writer {
    ink: Ink,
    engine: TextEngine,
    lang: Lang,
    rtl: bool,
    scale: f32,
}

impl Writer {
    fn style(&self, size: f32) -> TextStyle {
        TextStyle {
            line_height: LINE,
            direction: if self.rtl {
                Direction::Rtl
            } else {
                Direction::Ltr
            },
            ..TextStyle::new(size, self.lang).with_role(FontRole::Text)
        }
    }

    /// Fill, edge and text of one cell.
    fn cell(&mut self, page: usize, at: Spot, shown: &Shown, style: &CellStyle) {
        let fill = style.fill.map(rgb);
        if let Some(p) = self.ink.page(page) {
            if let Some(fill) = fill {
                p.fill_rect(at.x, at.y, at.w, at.h, fill);
            }
            p.stroke_rect(at.x, at.y, at.w, at.h, 0.4, GRID);
        }
        if shown.text.is_empty() {
            return;
        }
        let color = match (style.color, fill) {
            (Some(c), _) => rgb(c),
            (None, Some(f)) => ink_on(f),
            (None, None) if shown.error => WRONG,
            (None, None) => INK,
        };
        self.text(page, at, shown, style, color);
    }

    /// The text of a cell, placed as in the window: numbers and errors read left to right and
    /// stand at the end, everything else at the start. A number that does not fit is shown as
    /// `###` – cut off it would be another number.
    fn text(&mut self, page: usize, at: Spot, shown: &Shown, style: &CellStyle, ink: [u8; 3]) {
        let latin = shown.number || shown.error;
        let pad = PAD * self.scale;
        let width = (at.w - 2.0 * pad).max(1.0);
        let mut look = self.style(typography::BODY.points() * self.scale);
        look.overflow = match (style.wrap, latin) {
            (true, _) => Overflow::Wrap,
            (false, true) => Overflow::Clip,
            (false, false) => Overflow::Ellipsis,
        };
        if latin {
            look.direction = Direction::Ltr;
        }
        if style.bold {
            look.weight = Weight::Bold;
        }
        let mut layout = self.engine.layout(&shown.text, &look, Some(width));
        if latin && !style.wrap && layout.width > width {
            let one = self.engine.layout("#", &look, None).width.max(1.0);
            let hashes = "#".repeat((width / one).floor().max(1.0) as usize);
            layout = self.engine.layout(&hashes, &look, None);
        }
        // the sheet's start edge is the right one in a right-to-left sheet // physical
        let at_start = match style.align {
            Align::General => Some(!latin),
            Align::Start => Some(true),
            Align::End => Some(false),
            Align::Center => None,
        };
        let top = at.y + ((at.h - layout.height) / 2.0).max(0.0);
        for line in &layout.lines {
            if top + line.top + line.height > at.y + at.h + 0.5 && line.top > 0.0 {
                break;
            }
            let free = width - line.width;
            let x = match at_start {
                None => free / 2.0,
                Some(start) if start != self.rtl => 0.0,
                Some(_) => free,
            };
            let place = (at.x + pad + x, top + line.baseline);
            let slant = if style.italic { 0.21 } else { 0.0 };
            self.ink.line(page, (&layout, line), place, ink, slant);
        }
    }

    /// A small line in the margin: the name above, the page below.
    fn small(&mut self, page: usize, text: &str, size: (f32, f32), above: bool) {
        let width = size.0 - 2.0 * MARGIN;
        let look = self.style(SMALL).with_overflow(Overflow::Ellipsis);
        let layout = self.engine.layout(text, &look, Some(width));
        let Some(line) = layout.lines.first() else {
            return;
        };
        let y = if above {
            MARGIN / 2.0 - line.height / 2.0
        } else {
            size.1 - MARGIN / 2.0 - line.height / 2.0
        };
        // the name at the start edge, the page at the end edge
        let x = if above == self.rtl {
            width - line.width
        } else {
            0.0
        };
        let place = (MARGIN + x, y + line.baseline);
        self.ink.line(page, (&layout, line), place, PALE, 0.0);
    }
}

/// The shown sheet as a PDF.
pub fn pdf(printed: &Printed) -> io::Result<Vec<u8>> {
    let engine = TextEngine::new().map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
    let mut book = Book::of(printed.wb.clone(), None, Format::Xlsx);
    book.active = printed.active;
    book.names = printed.names.clone();
    let sheet = book.sheet().clone();
    // a file may name any row: nothing is laid out up to one that no sheet has
    let (rows, cols) = sheet.extent();
    if rows > MAX_ROWS || cols > MAX_COLS {
        return Err(io::Error::from(io::ErrorKind::FileTooLarge));
    }
    let name = format!("{} – {}", printed.title, sheet.name);
    let mut w = Writer {
        ink: Ink::new(&name),
        engine,
        lang: printed.lang,
        rtl: sheet.rtl,
        scale: SCREEN,
    };
    let Some(cut) = cut(&sheet) else {
        let page = w.ink.add_page(A4);
        w.small(page, &name, A4, true);
        return Ok(w.ink.finish());
    };
    let total = cut.across.len() * cut.down.len();
    if total > MAX_PAGES {
        return Err(io::Error::from(io::ErrorKind::FileTooLarge));
    }
    w.scale = cut.scale;
    for cols in &cut.across {
        for rows in &cut.down {
            let page = w.ink.add_page(cut.page);
            w.small(page, &name, cut.page, true);
            w.small(page, &format!("{} / {total}", page + 1), cut.page, false);
            let mut y = MARGIN;
            for &r in rows {
                let h = row_points(&sheet, r, false) * cut.scale;
                let mut along = MARGIN;
                for &c in cols {
                    let width = col_points(&sheet, c) * cut.scale;
                    let width = width.min(cut.page.0 - 2.0 * MARGIN);
                    let x = if sheet.rtl {
                        cut.page.0 - along - width
                    } else {
                        along
                    };
                    let at = Spot { x, y, w: width, h };
                    let shown = book.shown(r, c);
                    w.cell(page, at, &shown, &sheet.style(r, c));
                    along += width;
                }
                y += h;
            }
            w.ink.pdf.settle(page);
        }
    }
    Ok(w.ink.finish())
}

#[cfg(test)]
mod tests;
