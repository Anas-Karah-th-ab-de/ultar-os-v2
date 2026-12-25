//! Names in the formulas of a workbook: the columns of a table (`Sales[Amount]`,
//! `Sales[[#This Row],[Price]]`) and defined names (`VAT`). The model has neither, and a formula
//! that names one would only show `#NAME?` where Excel had a value. So each name becomes the
//! cells it stands for while the file is read: the formula calculates, and it still does after a
//! save, when the table and the name are gone. A name that is not there stays as it is.

use super::{attr, local, read_zip_entry};
use crate::sheet::{col_name, parse_range};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;

/// Longest formula put together here (Excel's own limit), so also the longest text of a name.
const MAX_FORMULA: usize = 8192;
/// Most tables of one sheet that are read. Whoever made the file says how often each is named.
const MAX_TABLES: usize = 256;

/// A table: where it lies and what its columns are called.
struct Table {
    sheet: usize,
    /// First and last row, header and totals included.
    rows: (u32, u32),
    header: bool,
    totals: bool,
    first_col: u32,
    /// In lower case, in their order.
    columns: Vec<String>,
}

/// A defined name: the sheet it holds for (`None`: all) and what it stands for.
type Defined = (Option<usize>, String);

/// The names of a workbook, in lower case.
#[derive(Default)]
pub(super) struct Names {
    sheets: Vec<String>,
    tables: HashMap<String, Table>,
    defined: HashMap<String, Vec<Defined>>,
}

/// Calls `f` for every element of `x`, and with the text inside it when it has ended.
fn walk(x: &[u8], f: &mut dyn FnMut(&BytesStart), end: &mut dyn FnMut(&[u8], &str)) {
    let (mut r, mut buf, mut text) = (Reader::from_reader(x), Vec::new(), String::new());
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                text.clear();
                f(&e);
            }
            Ok(Event::Empty(e)) => f(&e),
            Ok(Event::Text(t)) => text.push_str(&crate::xml_text::text(&t)),
            Ok(Event::GeneralRef(g)) => text.push_str(&crate::xml_text::reference(&g)),
            Ok(Event::End(e)) => {
                end(local(e.name().as_ref()), &text);
                text.clear();
            }
            Ok(Event::Eof) | Err(_) => return,
            _ => {}
        }
        buf.clear();
    }
}

/// The table in the part `x`, which lies on the sheet number `sheet`, with its name.
fn table(x: &[u8], sheet: usize) -> Option<(String, Table)> {
    let (mut head, mut columns) = (None, Vec::new());
    let mut take = |e: &BytesStart| match local(e.name().as_ref()) {
        b"table" => {
            let name = attr(e, b"displayName").or_else(|| attr(e, b"name"));
            let area = attr(e, b"ref").and_then(|v| parse_range(&v));
            let header = attr(e, b"headerRowCount").is_none_or(|n| n != "0");
            let totals = attr(e, b"totalsRowCount").is_some_and(|n| n != "0");
            let named = name.zip(area);
            head = named.map(|(name, area)| (name, area, header, totals));
        }
        b"tableColumn" => columns.extend(attr(e, b"name").map(|n| n.to_lowercase())),
        _ => {}
    };
    walk(x, &mut take, &mut |_, _| {});
    let (name, (_, from, to), header, totals) = head?;
    let table = Table {
        sheet,
        rows: (from.0, to.0),
        header,
        totals,
        first_col: from.1,
        columns,
    };
    Some((name.to_lowercase(), table))
}

impl Names {
    /// The names of the workbook in `bytes`, whose sheets (name, part) are `sheets`.
    pub fn read(bytes: &[u8], sheets: &[(String, String)]) -> Names {
        let mut names = Names {
            sheets: sheets.iter().map(|(name, _)| name.clone()).collect(),
            ..Names::default()
        };
        for (i, (_, path)) in sheets.iter().enumerate() {
            names.tables_of(bytes, i, path);
        }
        let workbook = read_zip_entry(bytes, "xl/workbook.xml").unwrap_or_default();
        let open = std::cell::RefCell::new(None);
        let mut begin = |e: &BytesStart| {
            if local(e.name().as_ref()) == b"definedName" {
                let sheet = attr(e, b"localSheetId").and_then(|n| n.parse::<usize>().ok());
                let name = attr(e, b"name").map(|n| n.to_lowercase());
                *open.borrow_mut() = name.map(|n| (n, sheet));
            }
        };
        let defined = &mut names.defined;
        walk(&workbook, &mut begin, &mut |_, text| {
            // (Excel's own, a print area: no formula names them)
            let named = open.borrow_mut().take();
            let named = named.filter(|(n, _)| !n.starts_with("_xlnm."));
            if let Some((name, sheet)) = named.filter(|_| text.len() <= MAX_FORMULA) {
                let there = defined.entry(name).or_default();
                there.push((sheet, text.to_owned()));
            }
        });
        names
    }

    /// Takes the tables that lie on the sheet number `sheet`, the part `path`.
    fn tables_of(&mut self, bytes: &[u8], sheet: usize, path: &str) {
        let Some((folder, file)) = path.rsplit_once('/') else {
            return;
        };
        let rels = read_zip_entry(bytes, &format!("{folder}/_rels/{file}.rels"));
        let mut parts = Vec::new();
        let mut take = |e: &BytesStart| {
            let target = attr(e, b"Target").unwrap_or_default();
            if let Some((_, file)) = target.rsplit_once("tables/") {
                parts.push(format!("xl/tables/{file}"));
            }
        };
        walk(&rels.unwrap_or_default(), &mut take, &mut |_, _| {});
        parts.sort();
        parts.dedup();
        parts.truncate(MAX_TABLES);
        for part in parts {
            let x = read_zip_entry(bytes, &part).unwrap_or_default();
            self.tables.extend(table(&x, sheet));
        }
    }

    /// `formula`, which stands in row `row` of the sheet number `sheet`, with cells in place of
    /// the names.
    pub fn plain(&self, formula: &str, sheet: usize, row: u32) -> String {
        if self.tables.is_empty() && self.defined.is_empty() {
            return formula.to_owned();
        }
        let (mut out, mut rest) = (String::with_capacity(formula.len()), formula);
        while let Some(c) = rest.chars().next() {
            let begins = c.is_alphabetic() || matches!(c, '_' | '\\');
            let long = match c {
                '"' | '\'' => quoted(rest, c),
                _ if begins => rest.find(|c| !in_name(c)).unwrap_or(rest.len()),
                // (a number, a `$`: what follows is no name of its own)
                _ if in_name(c) || c == '$' => {
                    rest.find(|c| !in_name(c) && c != '$').unwrap_or(rest.len())
                }
                _ => c.len_utf8(),
            };
            let (word, after) = rest.split_at(long);
            let stands = begins
                .then(|| self.stands(word, after, sheet, row))
                .flatten();
            let (text, used) = stands.unwrap_or_else(|| (word.to_owned(), 0));
            out.push_str(&text);
            rest = &after[used..];
            if out.len() > MAX_FORMULA {
                return formula.to_owned();
            }
        }
        out
    }

    /// What `word` stands for when `after` follows it, and how much of that belongs to it.
    fn stands(&self, word: &str, after: &str, sheet: usize, row: u32) -> Option<(String, usize)> {
        if after.starts_with(['(', '!']) {
            return None;
        }
        let word = word.to_lowercase();
        if let Some(table) = self.tables.get(&word) {
            let (spec, used) = match after.starts_with('[') {
                true => bracket(after)?,
                false => ("", 0),
            };
            let cells = table.cells(spec, (table.sheet == sheet).then_some(row))?;
            let place = self
                .sheets
                .get(table.sheet)
                .filter(|_| table.sheet != sheet);
            let place = match place {
                // (a name with an apostrophe cannot be written into a formula here)
                Some(name) if name.contains('\'') => return None,
                Some(name) => format!("'{name}'!"),
                None => String::new(),
            };
            return Some((format!("{place}{cells}"), used));
        }
        let all = self.defined.get(&word)?;
        let own = all.iter().find(|(s, _)| *s == Some(sheet));
        let (_, text) = own.or_else(|| all.iter().find(|(s, _)| s.is_none()))?;
        let text = text.trim();
        let bare = parse_range(text).is_some() || text.parse::<f64>().is_ok();
        let stands = if bare {
            text.to_owned()
        } else {
            format!("({text})")
        };
        (!text.is_empty()).then_some((stands, 0))
    }
}

/// A character of a name, a reference or a number.
fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?')
}

/// The length of the quoted piece `text` begins with (`"…"`, `'…'`), the marks included.
fn quoted(text: &str, mark: char) -> usize {
    text[1..].find(mark).map_or(text.len(), |end| end + 2)
}

/// What stands between the bracket `text` begins with and its end, and the length of both with
/// it. An apostrophe takes a bracket after it as a character.
fn bracket(text: &str) -> Option<(&str, usize)> {
    let (mut depth, mut taken) = (0u32, false);
    for (i, c) in text.char_indices() {
        match c {
            _ if taken => taken = false,
            '\'' => taken = true,
            '[' => depth += 1,
            ']' if depth == 1 => return Some((&text[1..i], i + 1)),
            ']' => depth -= 1,
            _ => {}
        }
    }
    None
}

impl Table {
    /// The cells `spec` names (what stands in the brackets); `row`: that of the formula when it
    /// lies on the table's sheet.
    fn cells(&self, spec: &str, row: Option<u32>) -> Option<String> {
        let (mut areas, mut columns) = (Vec::new(), Vec::new());
        let mut rest = spec.trim();
        if rest.starts_with('[') {
            while let Some((item, used)) = bracket(rest.trim_start_matches([',', ':', ' '])) {
                rest = &rest.trim_start_matches([',', ':', ' '])[used..];
                self.item(item, &mut areas, &mut columns)?;
            }
        } else if !rest.is_empty() {
            self.item(rest, &mut areas, &mut columns)?;
        }
        let (first, last) = (self.rows.0, self.rows.1);
        let data = (
            first + u32::from(self.header),
            last.checked_sub(u32::from(self.totals))?,
        );
        let mut rows = None;
        for area in &areas {
            let (a, b, there) = match area.as_str() {
                "#all" => (first, last, true),
                "#data" => (data.0, data.1, true),
                "#headers" => (first, first, self.header),
                "#totals" => (last, last, self.totals),
                "#this row" => {
                    let row = row.filter(|r| (data.0..=data.1).contains(r))?;
                    (row, row, true)
                }
                _ => return None,
            };
            let (from, to) = there.then(|| rows.unwrap_or((a, b)))?;
            rows = Some((from.min(a), to.max(b)));
        }
        let (from, to) = rows.unwrap_or(data);
        let all = (0, self.columns.len().checked_sub(1)?);
        let first_col = columns.first().map_or(all.0, |c| *c);
        let last_col = columns.last().map_or(all.1, |c| *c);
        // (the row of the formula goes along when the formula is copied, everything else stays)
        let fixed = if areas.iter().any(|a| a == "#this row") {
            ""
        } else {
            "$"
        };
        let cell = |row: u32, col: usize| {
            let col = col_name(self.first_col + col as u32);
            format!("${col}{fixed}{}", row + 1)
        };
        let (a, b) = (cell(from, first_col), cell(to, last_col));
        Some(if a == b { a } else { format!("{a}:{b}") })
    }

    /// One name in the brackets: a part of the table (`#Headers`) or a column.
    fn item(&self, item: &str, areas: &mut Vec<String>, columns: &mut Vec<usize>) -> Option<()> {
        let mut name = String::with_capacity(item.len());
        let mut taken = false;
        for c in item.chars() {
            if c == '\'' && !taken {
                taken = true;
            } else {
                (taken, _) = (false, name.push(c));
            }
        }
        let name = name.to_lowercase();
        if item.starts_with('#') {
            areas.push(name);
        } else {
            columns.push(self.columns.iter().position(|c| *c == name)?);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Sales` on the first sheet: B2:D6, a header, three rows, a row of totals; `Plain` on the
    /// second: A1:A3 without either; the names VAT and Area, the latter with another meaning
    /// on the second sheet.
    fn names() -> Names {
        let table = |sheet, rows, marks: (bool, bool), first_col, columns: &[&str]| Table {
            sheet,
            rows,
            header: marks.0,
            totals: marks.1,
            first_col,
            columns: columns.iter().map(|c| (*c).to_owned()).collect(),
        };
        let sales = table(0, (1, 5), (true, true), 1, &["item", "price", "a[b]#"]);
        let plain = table(1, (0, 2), (false, false), 0, &["one"]);
        let defined = [
            ("vat", vec![(None, "0.19".to_owned())]),
            ("sum_", vec![(None, "1+2".to_owned())]),
            (
                "area",
                vec![
                    (None, "'Blatt 1'!$A$1:$A$2".to_owned()),
                    (Some(1), "$C$3".to_owned()),
                ],
            ),
        ];
        Names {
            sheets: vec!["Blatt 1".into(), "Zwei".into()],
            tables: [("sales".into(), sales), ("plain".into(), plain)].into(),
            defined: defined.map(|(n, d)| (n.to_owned(), d)).into(),
        }
    }

    #[test]
    fn every_way_to_name_a_part_of_a_table() {
        let names = names();
        // (the formula stands in row 4 of the first sheet)
        for (formula, cells) in [
            ("SUM(Sales[Price])", "SUM($C$3:$C$5)"),
            ("sales[[#This Row],[Price]]*2", "$C4*2"),
            ("Sales[[#This Row],[Item]:[Price]]", "$B4:$C4"),
            ("Sales[#All]", "$B$2:$D$6"),
            ("Sales[]", "$B$3:$D$5"),
            ("ROWS(Sales)", "ROWS($B$3:$D$5)"),
            ("Sales[[#Headers],[Price]]", "$C$2"),
            ("Sales[[#Totals],[Price]]", "$C$6"),
            ("Sales[[#Headers],[#Data],[Item]]", "$B$2:$B$5"),
            ("Sales[a'[b']'#]", "$D$3:$D$5"),
            ("SUM(Plain[One])", "SUM('Zwei'!$A$1:$A$3)"),
        ] {
            assert_eq!(names.plain(formula, 0, 3), cells, "{formula}");
        }
    }

    #[test]
    fn defined_names_stand_for_their_text_and_a_sheet_has_its_own() {
        let names = names();
        assert_eq!(names.plain("B2*VAT", 0, 0), "B2*0.19");
        assert_eq!(names.plain("2*sum_", 0, 0), "2*(1+2)");
        assert_eq!(names.plain("SUM(Area)", 0, 0), "SUM('Blatt 1'!$A$1:$A$2)");
        assert_eq!(names.plain("Area+1", 1, 0), "$C$3+1");
    }

    /// Whoever made the file says how many tables a sheet has and how long a name's text is: only
    /// so many are read, and a text longer than any formula stands for nothing.
    #[test]
    fn a_file_does_not_say_how_long_its_names_take() {
        let mut files = vec![(String::new(), String::new()); 2];
        for i in 0..300 {
            files[0].1 += &format!(r#"<Relationship Target="../tables/table{i}.xml"/>"#);
            let table =
                format!(r#"<table name="T{i}" ref="A1:A3"><tableColumn name="x"/></table>"#);
            files.push((format!("xl/tables/table{i}.xml"), table));
        }
        files[0].0 = "xl/worksheets/_rels/sheet1.xml.rels".into();
        let long = "1+".repeat(MAX_FORMULA);
        let name = |n: &str, text: &str| format!(r#"<definedName name="{n}">{text}</definedName>"#);
        let both = name("Long", &long) + &name("VAT", "0.19");
        files[1] = ("xl/workbook.xml".into(), both);
        let parts: Vec<(&str, &[u8])> = files.iter().map(|f| (&*f.0, f.1.as_bytes())).collect();
        let bytes = crate::docx::zip_write(&parts).unwrap();
        let sheet = ("S".to_owned(), "xl/worksheets/sheet1.xml".to_owned());
        let names = Names::read(&bytes, &[sheet]);
        assert_eq!(names.tables.len(), 256);
        assert_eq!(names.plain("Long+VAT", 0, 0), "Long+0.19");
    }

    #[test]
    fn what_is_no_name_stays() {
        let names = names();
        for formula in [
            "SUM(A1:B2)",
            "\"Sales[Price] VAT\"&'VAT'!A1",
            "VAT(1)",
            "Area!B2",
            "Sales[Missing]",
            "Sales[[#This Row]",
            "Sales[[#Nonsense],[Price]]",
            "Other[Price]",
            "Plain[[#Headers],[One]]",
            "Plain[[#This Row],[One]]",
            "",
            "'",
        ] {
            assert_eq!(names.plain(formula, 0, 3), formula);
        }
        // a header row is no row of data
        let header = "Sales[[#This Row],[Price]]";
        assert_eq!(names.plain(header, 0, 1), header);
    }
}
