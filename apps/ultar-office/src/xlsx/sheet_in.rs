//! One worksheet part (`xl/worksheets/sheetN.xml`): cells, column widths, row heights,
//! the frozen pane and the direction.

use super::package::broken;
use super::strings::Texts;
use super::{attr, local, MAX_CELLS, MAX_PART_BYTES, TOO_LARGE};
use crate::cells::At;
use crate::sheet::{exact, parse_cell, Sheet, Value};
use crate::sheet_refs::{move_refs, MAX_COLS, MAX_ROWS};
use crate::style::CellStyle;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::BufRead;

/// What the sheets of a workbook may still hold together. Whoever made the file says how often a
/// text stands in its cells: a few kilobytes could ask for any amount of memory.
pub(super) struct Room {
    cells: usize,
    /// Bytes of what stands in them.
    content: usize,
    /// Empty cells with a look; those behind them stay plain.
    looks: usize,
}

impl Room {
    pub(super) fn new() -> Room {
        Room {
            cells: MAX_CELLS,
            content: MAX_PART_BYTES as usize,
            looks: MAX_CELLS / 4,
        }
    }

    /// One more cell with `content`.
    fn take(&mut self, content: &str) -> Result<(), String> {
        self.cells = self.cells.checked_sub(1).ok_or(TOO_LARGE)?;
        self.more(content.len())
    }

    /// So many bytes more in the cells there are.
    pub(super) fn more(&mut self, content: usize) -> Result<(), String> {
        self.content = self.content.checked_sub(content).ok_or(TOO_LARGE)?;
        Ok(())
    }
}

/// What the text that comes next belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Inside {
    Nothing,
    /// The value of the cell (`<v>`) or its text (`<t>`).
    Value,
    Formula,
}

/// The state while the events of one sheet go by.
struct SheetReader<'a> {
    sh: Sheet,
    texts: &'a Texts,
    styles: &'a [CellStyle],
    room: &'a mut Room,
    /// Position of the cell whose content is being read.
    cur: Option<(u32, u32)>,
    typ: String,
    val: String,
    formula: Option<String>,
    /// The number of the shared formula this cell takes part in (`<f t="shared" si="…">`).
    shared: Option<u32>,
    /// The shared formulas so far: the cell that spells one out, and its text.
    shares: HashMap<u32, ((u32, u32), String)>,
    inside: Inside,
    next_col: u32,
    row_no: u32,
    style_idx: Option<u32>,
}

impl SheetReader<'_> {
    fn row(&mut self, e: &BytesStart) {
        self.row_no = attr(e, b"r")
            .and_then(|v| v.parse::<u32>().ok())
            .map(|v| v.saturating_sub(1))
            .unwrap_or(self.row_no);
        self.next_col = 0;
        if let Some(h) = attr(e, b"ht").and_then(|v| v.parse::<f32>().ok()) {
            self.sh.heights.insert(self.row_no, h);
        }
    }

    fn pane(&mut self, e: &BytesStart) {
        let n = |k: &[u8], most: u32| {
            attr(e, k)
                .and_then(|v| v.parse::<f64>().ok())
                .map_or(0, |v| (v as u32).min(most - 1))
        };
        self.sh.frozen_cols = n(b"xSplit", MAX_COLS);
        self.sh.frozen_rows = n(b"ySplit", MAX_ROWS);
    }

    fn cols(&mut self, e: &BytesStart) {
        if let (Some(a), Some(b), Some(w)) = (attr(e, b"min"), attr(e, b"max"), attr(e, b"width")) {
            if let (Ok(a), Ok(b), Ok(w)) = (a.parse::<u32>(), b.parse::<u32>(), w.parse::<f32>()) {
                for c in a..=b.min(a.saturating_add(200)).min(MAX_COLS) {
                    self.sh.widths.insert(c.saturating_sub(1), w);
                }
            }
        }
    }

    fn cell(&mut self, e: &BytesStart, empty: bool) {
        let name = attr(e, b"r").unwrap_or_default();
        let pos = parse_cell(&name).unwrap_or_else(|| {
            // behind the last row of the format (the recovery copy of a very long list) a cell
            // has no name that counts, but still its column
            let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
            let col = parse_cell(&format!("{letters}1")).map_or(self.next_col, |(_, c)| c);
            (self.row_no, col)
        });
        self.next_col = pos.1.saturating_add(1);
        self.typ = attr(e, b"t").unwrap_or_default();
        self.style_idx = attr(e, b"s").and_then(|v| v.parse().ok());
        self.val.clear();
        self.formula = None;
        self.shared = None;
        // (one without a name beside the last column stands nowhere)
        let there = Some(pos).filter(|(_, c)| *c < MAX_COLS);
        self.cur = there.filter(|_| !empty);
        if let Some(at) = there.filter(|_| empty && self.room.looks > 0) {
            self.room.looks -= usize::from(self.look(at));
        }
    }

    /// Gives the cell at a place the look it names; `false`: it is a plain one.
    fn look(&mut self, at: At) -> bool {
        let style = self.style_idx.and_then(|i| self.styles.get(i as usize));
        let style = style.filter(|st| !st.is_default());
        if let Some(st) = style {
            self.sh.styles.insert(at, st.clone());
        }
        style.is_some()
    }

    fn open(&mut self, e: &BytesStart, empty: bool) {
        match local(e.name().as_ref()) {
            b"row" => {
                self.row(e);
                self.row_no = self.row_no.saturating_add(u32::from(empty));
            }
            b"sheetView" => {
                self.sh.rtl =
                    matches!(attr(e, b"rightToLeft").as_deref(), Some("1") | Some("true"));
            }
            b"pane" if attr(e, b"state").as_deref() == Some("frozen") => self.pane(e),
            b"c" => self.cell(e, empty),
            b"v" | b"t" if !empty => self.inside = Inside::Value,
            b"f" => {
                self.inside = if empty {
                    Inside::Nothing
                } else {
                    Inside::Formula
                };
                self.formula = Some(String::new());
                let shared = attr(e, b"t").as_deref() == Some("shared");
                let number = attr(e, b"si").and_then(|v| v.parse().ok());
                self.shared = number.filter(|_| shared);
            }
            b"col" => self.cols(e),
            _ => {}
        }
    }

    fn text(&mut self, s: &str) {
        match (self.inside, self.formula.as_mut()) {
            (Inside::Value, _) => self.val.push_str(s),
            (Inside::Formula, Some(formula)) => formula.push_str(s),
            _ => {}
        }
    }

    /// The content of the finished cell as the raw text of a sheet cell.
    fn raw(&self) -> String {
        let typ = self.typ.as_str();
        let raw = match (&self.formula, typ) {
            (Some(f), _) if !f.is_empty() => format!("={f}"),
            (_, "s") => self
                .val
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| self.texts.get(i))
                .unwrap_or_default()
                .to_owned(),
            (_, "b") => {
                if self.val.trim() == "1" {
                    "TRUE".into()
                } else {
                    "FALSE".into()
                }
            }
            (_, "str") | (_, "inlineStr") => self.val.clone(),
            // an error value typed into a cell: kept as the error it is
            (_, "e") => format!("={}", self.val.trim()),
            _ => match self.val.trim().parse::<f64>() {
                Ok(n) if n.is_finite() => exact(n),
                _ => self.val.clone(),
            },
        };
        // text that looks like a number or a formula stays text
        let looks_typed =
            raw.starts_with('=') || crate::sheet::literal(&raw) != Value::Text(raw.clone());
        if matches!(typ, "s" | "str" | "inlineStr")
            && self.formula.is_none()
            && looks_typed
            && !raw.is_empty()
        {
            format!("'{raw}")
        } else {
            raw
        }
    }

    /// Excel writes a formula that was filled over many cells once, in the first of them; the
    /// others only name its number. Each gets the formula as it reads there.
    fn share(&mut self, at: (u32, u32)) {
        let (Some(number), Some(formula)) = (self.shared.take(), self.formula.as_mut()) else {
            return;
        };
        if !formula.is_empty() {
            self.shares.insert(number, (at, formula.clone()));
        } else if let Some((from, text)) = self.shares.get(&number) {
            let away = |to: u32, from: u32| i64::from(to) - i64::from(from);
            *formula = move_refs(text, away(at.0, from.0), away(at.1, from.1));
        }
    }

    fn end_cell(&mut self) -> Result<(), String> {
        let Some((r, c)) = self.cur.take() else {
            return Ok(());
        };
        self.share((r, c));
        let raw = self.raw();
        self.room.take(&raw)?;
        if raw.is_empty() {
            self.sh.cells.remove(&(r, c));
        } else {
            self.sh.cells.insert((r, c), raw);
        }
        self.look((r, c));
        Ok(())
    }

    fn close(&mut self, name: &[u8]) -> Result<(), String> {
        match name {
            b"v" | b"t" | b"f" => self.inside = Inside::Nothing,
            b"row" => self.row_no = self.row_no.saturating_add(1),
            b"c" => return self.end_cell(),
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn read_sheet(
    part: impl BufRead,
    name: &str,
    (texts, styles): (&Texts, &[CellStyle]),
    room: &mut Room,
) -> Result<Sheet, String> {
    let mut rd = SheetReader {
        sh: Sheet::new(name),
        texts,
        styles,
        room,
        cur: None,
        typ: String::new(),
        val: String::new(),
        formula: None,
        shared: None,
        shares: HashMap::new(),
        inside: Inside::Nothing,
        next_col: 0,
        row_no: 0,
        style_idx: None,
    };
    let mut r = Reader::from_reader(part);
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => rd.open(e, false),
            Ok(Event::Empty(ref e)) => rd.open(e, true),
            Ok(Event::Text(t)) => rd.text(&crate::xml_text::text(&t)),
            Ok(Event::GeneralRef(g)) => rd.text(&crate::xml_text::reference(&g)),
            Ok(Event::End(ref e)) => rd.close(local(e.name().as_ref()))?,
            Ok(Event::Eof) => break,
            Err(e) => return Err(broken(name, &e)),
            _ => {}
        }
        buf.clear();
    }
    Ok(rd.sh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_rows_keep_their_columns_and_frozen_ones_end_with_the_sheet() {
        let none = (&Texts::default(), &[][..]);
        let read = |x: &str| read_sheet(x.as_bytes(), "S", none, &mut Room::new()).unwrap();
        let far = r#"<row r="1048577"><c r="A1048577"><v>1</v></c><c r="C1048577"><v>2</v></c>"#;
        let far = read(&format!("{far}<c><v>3</v></c></row>"));
        assert_eq!((far.get(MAX_ROWS, 1), far.get(MAX_ROWS, 2)), ("", "2"));
        assert_eq!(far.get(MAX_ROWS, 3), "3");
        // any number may stand in a file; what goes over the frozen rows counts to it
        let pane = read(r#"<pane state="frozen" xSplit="9e18" ySplit="9e18"/>"#);
        let frozen = (pane.frozen_rows, pane.frozen_cols);
        assert_eq!(frozen, (MAX_ROWS - 1, MAX_COLS - 1));
        // the numbers end, and the sheet has a last column
        let last = r#"<row r="4294967295"></row><row><c><v>1</v></c></row><row/>"#;
        assert_eq!(read(last).cells.len(), 1);
        let last = r#"<col min="4294967295" max="4294967295" width="9"/>"#;
        let over = r#"<col min="16384" max="16390" width="8"/>"#;
        assert_eq!(read(&format!("{last}{over}")).widths.len(), 1);
        let beside = r#"<row r="1"><c r="XFD1"><v>1</v></c><c><v>2</v></c></row>"#;
        assert_eq!(read(beside).cells.len(), 1);
        // an empty row is one as well
        assert_eq!(read("<row/><row><c><v>1</v></c></row>").get(1, 0), "1");
    }

    /// An empty cell has a look as well, but no file fills the memory with them.
    #[test]
    fn the_looks_of_empty_cells_end_where_the_room_does() {
        let bold = CellStyle {
            bold: true,
            ..CellStyle::default()
        };
        let styles = (&Texts::default(), &[CellStyle::default(), bold][..]);
        let row = r#"<row><c s="0"/><c s="1"/><c/><c s="1"/><c s="1"/><c s="1"><v>1</v></c></row>"#;
        for (looks, there) in [(9, vec![1, 3, 4, 5]), (2, vec![1, 3, 5])] {
            let mut room = Room {
                looks,
                ..Room::new()
            };
            let sheet = read_sheet(row.as_bytes(), "S", styles, &mut room).unwrap();
            assert!(sheet.styles.keys().map(|at| at.1).eq(there));
            assert_eq!(sheet.cells.len(), 1);
        }
    }
}
