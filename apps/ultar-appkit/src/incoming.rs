//! Rows from a sheet for a table the app already has ("Read a sheet"): the first row names the
//! columns, a column belongs to the field of that name. What is new, what the table has already
//! and what does not fit is counted first; nothing is kept before the person agreed.

use crate::data::{self, Row};
use crate::import::MAX_ROWS;
use crate::plan::{Field, FieldKind, Table};
use std::collections::HashSet;
use ultar_i18n::arabic::{fold_letter, is_ignorable};

/// What a sheet brings for a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    /// The table's id.
    pub table: String,
    /// The file's name.
    pub file: String,
    /// The rows that are new.
    pub rows: Vec<Row>,
    /// How many rows the table has already (they stay as they are).
    pub known: usize,
    /// The lines of the sheet, counted as it shows them, that do not fit the fields.
    pub unfit: Vec<usize>,
    /// The columns that belong to no field.
    pub unused: Vec<String>,
    /// How many rows are more than the app keeps.
    pub over: usize,
}

/// Why a sheet brings nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// No row with text in it.
    Empty,
    /// No column has the name of a field.
    NoColumn,
}

/// A name as it is compared: letters and digits only, case and the forms of Arabic letters aside.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| !is_ignorable(*c)).map(fold_letter);
    let letters = letters.filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// `text` as `field` keeps it: a choice as the plan writes it.
fn kept(field: &Field, text: &str) -> String {
    let text = text.trim();
    let same = |c: &&String| plain(c) == plain(text);
    let choice = (field.kind == FieldKind::Choice)
        .then(|| field.choices.iter().find(same))
        .flatten();
    choice.map_or_else(|| text.to_owned(), Clone::clone)
}

/// `text` as two entries of `field` are compared: numbers and days by what they are.
fn value(field: &Field, text: &str) -> String {
    let text = text.trim();
    let read = match field.kind {
        FieldKind::Number | FieldKind::Money => data::number(text).map(data::plain),
        FieldKind::Date => data::date(text).map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}")),
        FieldKind::Flag => data::flag(text).map(|yes| yes.to_string()),
        FieldKind::Text | FieldKind::Code | FieldKind::Choice => None,
    };
    read.unwrap_or_else(|| text.to_lowercase())
}

/// What tells rows apart: the code where a row has one, else everything the sheet has columns for.
fn key(row: &Row, code: Option<&Field>, fields: &[&Field]) -> String {
    let of = |f: &Field| value(f, row.get(&f.id).map_or("", String::as_str));
    match code.map(of).filter(|c| !c.is_empty()) {
        Some(code) => code,
        None => fields.iter().map(|f| of(f) + "\u{1f}").collect(),
    }
}

/// Compares the sheet `grid` of `file` with `table` and the rows it `has`.
pub fn read(
    table: &Table,
    has: &[Row],
    grid: &[Vec<String>],
    file: &str,
) -> Result<Incoming, Fault> {
    let filled = |r: &[String]| r.iter().any(|c| !c.trim().is_empty());
    let top = grid.iter().position(|r| filled(r)).ok_or(Fault::Empty)?;
    let mut columns: Vec<(usize, &Field)> = Vec::new();
    let mut unused = Vec::new();
    for (c, name) in grid[top].iter().enumerate() {
        let wanted = plain(name);
        let named = |f: &&Field| plain(&f.name) == wanted || plain(&f.id) == wanted;
        let free = |f: &&Field| !columns.iter().any(|(_, taken)| taken.id == f.id);
        match table.fields.iter().filter(free).find(named) {
            Some(f) if !wanted.is_empty() => columns.push((c, f)),
            _ if !name.trim().is_empty() => unused.push(name.trim().to_owned()),
            _ => {}
        }
    }
    if columns.is_empty() {
        return Err(Fault::NoColumn);
    }
    let fields: Vec<&Field> = columns.iter().map(|(_, f)| *f).collect();
    let code = fields.iter().copied().find(|f| f.kind == FieldKind::Code);
    let mut there: HashSet<String> = has.iter().map(|r| key(r, code, &fields)).collect();
    let mut found = Incoming {
        table: table.id.clone(),
        file: file.to_owned(),
        rows: Vec::new(),
        known: 0,
        unfit: Vec::new(),
        unused,
        over: 0,
    };
    let body = grid.iter().enumerate().skip(top + 1);
    for (line, cells) in body.filter(|(_, r)| filled(r)) {
        let cell = |&(c, f): &(usize, &Field)| {
            let text = kept(f, cells.get(c).map_or("", String::as_str));
            (!text.is_empty()).then(|| (f.id.clone(), text))
        };
        let row: Row = columns.iter().filter_map(cell).collect();
        if row.is_empty() || data::unfit(table, &row).is_some() {
            found.unfit.push(line + 1);
        } else if has.len() + found.rows.len() >= MAX_ROWS {
            found.over += 1;
        } else if there.insert(key(&row, code, &fields)) {
            found.rows.push(row);
        } else {
            found.known += 1;
        }
    }
    Ok(found)
}
