//! The standard documents: the rows of a table as a document (title, date, table, sums) and
//! as a PDF file through the word processor's export (shaped text, Arabic included).

use crate::data::{self, Row};
use crate::plan::{FieldKind, Table};
use ultar_i18n::{Arg, Translator};
use ultar_office::doc::{Block, Document, Para, Style};
use ultar_office::sheet::Value;
use ultar_office::style::{to_excel_date, CellStyle};

/// Most rows of one document's table.
pub const MAX_ROWS: usize = 5000;

fn cell(table: &Table, row: &Row, field: &str, tr: &Translator) -> String {
    let value = row.get(field).map_or("", String::as_str);
    match table.field(field).map(|f| f.kind) {
        Some(FieldKind::Flag) if !value.is_empty() => {
            let key = if data::flag(value) == Some(true) {
                "appkit.yes"
            } else {
                "appkit.no"
            };
            tr.t(key).into_owned()
        }
        Some(FieldKind::Money) => {
            data::number(value).map_or_else(|| value.to_owned(), |n| format!("{n:.2}"))
        }
        _ => value.to_owned(),
    }
}

fn grid(table: &Table, rows: &[&Row], fields: &[String], tr: &Translator) -> Block {
    let names = fields
        .iter()
        .filter_map(|f| table.field(f))
        .map(|f| f.name.clone())
        .collect();
    let mut lines: Vec<Vec<String>> = vec![names];
    for row in rows.iter().take(MAX_ROWS) {
        lines.push(fields.iter().map(|f| cell(table, row, f, tr)).collect());
    }
    Block::Table(lines)
}

fn shown(table: &Table, fields: &[String]) -> Vec<String> {
    let known: Vec<String> = fields
        .iter()
        .filter(|f| table.field(f).is_some())
        .cloned()
        .collect();
    if known.is_empty() {
        table.fields.iter().map(|f| f.id.clone()).collect()
    } else {
        known
    }
}

fn head(title: &str, date: &str, count: usize, tr: &Translator) -> Vec<Block> {
    let made = tr.t_args("appkit.doc.made", &[("date", Arg::Str(date))]);
    let rows = tr.t_args(
        "appkit.doc.rows",
        &[("count", Arg::Int(i64::try_from(count).unwrap_or(i64::MAX)))],
    );
    vec![
        Block::Para(Para::new(Style::Title, title)),
        Block::Para(Para::new(Style::Normal, &format!("{made} · {rows}"))),
    ]
}

/// The list document: title (the person's own, or the kit's word), date, the rows as a table,
/// and the sum of every shown number field.
pub fn list(
    table: &Table,
    rows: &[Row],
    fields: &[String],
    title: &str,
    date: &str,
    tr: &Translator,
) -> Document {
    let fields = shown(table, fields);
    let title = if title.trim().is_empty() {
        format!("{} – {}", tr.t("appkit.doc.list"), table.name)
    } else {
        title.to_owned()
    };
    let all: Vec<&Row> = rows.iter().collect();
    let mut blocks = head(&title, date, rows.len(), tr);
    blocks.push(grid(table, &all, &fields, tr));
    for f in fields
        .iter()
        .filter_map(|f| table.field(f))
        .filter(|f| f.kind.numeric())
    {
        let sum = data::sum(rows, &f.id);
        let sum = if f.kind == FieldKind::Money {
            format!("{sum:.2}")
        } else {
            data::plain(sum)
        };
        let line = tr.t_args(
            "appkit.doc.total",
            &[("field", Arg::Str(&f.name)), ("sum", Arg::Str(&sum))],
        );
        blocks.push(Block::Para(Para::new(Style::Normal, &line)));
    }
    Document {
        blocks,
        ..Document::default()
    }
}

/// The stock overview: all rows, then the ones at or below their minimum in a second table.
pub fn stock(table: &Table, rows: &[Row], title: &str, date: &str, tr: &Translator) -> Document {
    let title = if title.trim().is_empty() {
        format!("{} – {}", tr.t("appkit.doc.stock"), table.name)
    } else {
        title.to_owned()
    };
    let mut doc = list(table, rows, &[], &title, date, tr);
    let low = data::low_stock(table, rows);
    let count = Arg::Int(i64::try_from(low.len()).unwrap_or(i64::MAX));
    doc.blocks.push(Block::Para(Para::new(
        Style::Normal,
        &tr.t_args("appkit.doc.low", &[("count", count)]),
    )));
    if !low.is_empty() {
        doc.blocks.push(Block::Para(Para::new(
            Style::H1,
            &tr.t("appkit.doc.low_title"),
        )));
        doc.blocks.push(grid(table, &low, &shown(table, &[]), tr));
    }
    doc
}

/// One row as a sheet: every field with its name.
pub fn row(table: &Table, row: &Row, title: &str, date: &str, tr: &Translator) -> Document {
    let title = if title.trim().is_empty() {
        table.name.clone()
    } else {
        title.to_owned()
    };
    let mut blocks = head(&title, date, 1, tr);
    let lines = table
        .fields
        .iter()
        .map(|f| vec![f.name.clone(), cell(table, row, &f.id, tr)])
        .collect();
    blocks.push(Block::Table(lines));
    Document {
        blocks,
        ..Document::default()
    }
}

/// `doc` as a PDF file (`None` when the fonts could not be set up).
pub fn pdf(doc: Document, title: &str) -> Option<Vec<u8>> {
    let doc = ultar_doc::state::Doc::from_document(doc);
    ultar_doc::export::to_pdf(&doc, title).ok()
}

/// The rows as an `.xlsx` file: the field names in the first row.
pub fn sheet(table: &Table, rows: &[Row]) -> Option<Vec<u8>> {
    let mut book = ultar_office::sheet::Workbook::new();
    let page = book.sheets.first_mut()?;
    for (c, f) in table.fields.iter().enumerate() {
        page.set(0, u32::try_from(c).ok()?, &typed_text(&f.name));
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, f) in table.fields.iter().enumerate() {
            let (r, c) = (u32::try_from(r + 1).ok()?, u32::try_from(c).ok()?);
            let value = row.get(&f.id).map_or("", String::as_str);
            page.set(r, c, &sheet_cell(f.kind, value));
            if f.kind == FieldKind::Date && !value.is_empty() {
                let day = CellStyle {
                    num_fmt: "yyyy-mm-dd".to_owned(),
                    ..CellStyle::default()
                };
                page.set_style(r, c, day);
            }
        }
    }
    ultar_office::xlsx::write(&book).ok()
}

/// `text` as the cell of a sheet holds it when it is meant as text: what reads as a number (a code
/// with leading zeros) or as a formula is marked as text.
fn typed_text(text: &str) -> String {
    let read = ultar_office::sheet::literal(text);
    let plain = matches!(&read, Value::Text(t) if t == text) && !text.starts_with(['=', '\'']);
    if plain || text.is_empty() {
        text.to_owned()
    } else {
        format!("'{text}")
    }
}

/// A value as the sheet holds it: numbers and days as such, whatever way they were typed.
fn sheet_cell(kind: FieldKind, value: &str) -> String {
    let read = match kind {
        FieldKind::Number | FieldKind::Money => data::number(value).map(data::plain),
        FieldKind::Date => {
            data::date(value).map(|(y, m, d)| data::plain(to_excel_date(y, m, d)))
        }
        _ => None,
    };
    read.unwrap_or_else(|| typed_text(value))
}
