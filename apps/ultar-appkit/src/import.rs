//! Starting an app from a sheet the person already keeps – an Excel stock list, a customer
//! list: the first row with text becomes the fields, the rows below become the data, and the
//! plan gets the screens and documents such a list usually needs.

use crate::data::{self, Row};
use crate::plan::{id_of, Field, FieldKind, Plan, Screen, Stock, Table, Use};
use ultar_office::sheet::Workbook;
use ultar_office::style::{excel_date, is_date};

/// Most rows read from a sheet.
pub const MAX_ROWS: usize = 20_000;

fn named(name: &str, meaning: &str) -> bool {
    let n = name.to_lowercase();
    data::words(meaning).iter().any(|w| n.contains(w))
}

/// The kind of a column from its name and its values.
fn kind_of(name: &str, values: &[&str]) -> (FieldKind, Vec<String>) {
    let held: Vec<&str> = values
        .iter()
        .copied()
        .filter(|v| !v.trim().is_empty())
        .collect();
    let all = |test: &dyn Fn(&str) -> bool| !held.is_empty() && held.iter().all(|v| test(v));
    if named(name, "code") {
        return (FieldKind::Code, Vec::new());
    }
    if all(&|v| data::number(v).is_some()) {
        let money = named(name, "money");
        return (
            if money {
                FieldKind::Money
            } else {
                FieldKind::Number
            },
            Vec::new(),
        );
    }
    if all(&|v| data::date(v).is_some()) {
        return (FieldKind::Date, Vec::new());
    }
    if all(&|v| !v.trim().is_empty() && data::flag(v).is_some()) {
        return (FieldKind::Flag, Vec::new());
    }
    let mut distinct: Vec<String> = held.iter().map(|v| v.trim().to_owned()).collect();
    distinct.sort();
    distinct.dedup();
    // few different values that repeat: a choice (a status, a category, a unit)
    if held.len() >= 8 && distinct.len() <= 8 && distinct.len() * 3 <= held.len() {
        return (FieldKind::Choice, distinct);
    }
    (FieldKind::Text, Vec::new())
}

fn fields_of(head: &[String], body: &[Vec<String>]) -> Vec<Field> {
    let mut fields: Vec<Field> = Vec::new();
    for (c, name) in head.iter().enumerate() {
        if name.trim().is_empty() {
            continue;
        }
        let values: Vec<&str> = body
            .iter()
            .map(|r| r.get(c).map_or("", String::as_str))
            .collect();
        let (kind, choices) = kind_of(name, &values);
        let mut id = id_of(name);
        if id.is_empty() || fields.iter().any(|f| f.id == id) {
            id = format!("{id}_{}", c + 1);
        }
        fields.push(Field {
            id,
            name: name.trim().to_owned(),
            kind,
            choices,
            required: false,
        });
    }
    fields
}

fn stock_of(fields: &[Field]) -> Option<Stock> {
    let number = |words: &str| {
        fields
            .iter()
            .find(|f| f.kind == FieldKind::Number && named(&f.name, words))
    };
    // a minimum column names the quantity too ("Mindestbestand"): find it first, then the other
    let minimum = number("minimum");
    let quantity = fields.iter().find(|f| {
        f.kind == FieldKind::Number
            && named(&f.name, "quantity")
            && minimum.is_none_or(|m| m.id != f.id)
    })?;
    Some(Stock {
        quantity: quantity.id.clone(),
        minimum: minimum.map(|m| m.id.clone()),
    })
}

fn part(part: &str, table: &str, params: &[(&str, &str)]) -> Use {
    Use {
        part: part.to_owned(),
        table: table.to_owned(),
        fields: Vec::new(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

/// The screens and documents a list usually needs: overview with numbers, entry, search.
fn plan_for(name: &str, table: Table) -> Plan {
    let t = table.id.clone();
    let stock = table.stock.is_some();
    let price = table
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Money)
        .map(|f| f.id.clone());
    let mut overview = vec![part("count", &t, &[("id", "rows")])];
    let mut shown = String::from("rows");
    if stock {
        overview.push(part("low_stock", &t, &[("id", "low")]));
        shown.push_str(",low");
        if let Some(price) = &price {
            overview.push(part(
                "stock_value",
                &t,
                &[("id", "value"), ("price", price)],
            ));
            shown.push_str(",value");
        }
    }
    overview.insert(0, part("tiles", &t, &[("show", &shown)]));
    overview.extend([part("search", &t, &[]), part("table", &t, &[])]);
    let mut entry = vec![part("form", &t, &[])];
    if stock {
        entry.extend([part("stock_in", &t, &[]), part("stock_out", &t, &[])]);
    }
    entry.extend([
        part("import_sheet", &t, &[]),
        part("export_sheet", &t, &[]),
        part("delete_row", &t, &[]),
    ]);
    let screen = |id: &str, parts: Vec<Use>| Screen {
        id: id.to_owned(),
        title: format!("appkit.screen.{id}"),
        parts,
    };
    let mut documents = vec![part("pdf_list", &t, &[]), part("sheet", &t, &[])];
    if stock {
        documents.insert(0, part("pdf_stock", &t, &[]));
    }
    Plan {
        name: name.trim().to_owned(),
        tables: vec![table],
        screens: vec![
            screen("overview", overview),
            screen("entry", entry),
            screen(
                "search",
                vec![
                    part("search", &t, &[]),
                    part("list", &t, &[]),
                    part("detail", &t, &[]),
                ],
            ),
        ],
        documents,
    }
}

/// An app from a grid of cells (rows of texts): the first row that holds text names the
/// fields. `None` when there is no such row or no column with a name.
pub fn from_grid(name: &str, grid: &[Vec<String>]) -> Option<(Plan, Vec<Row>)> {
    let top = grid
        .iter()
        .position(|r| r.iter().any(|c| !c.trim().is_empty()))?;
    let (head, body) = (&grid[top], &grid[top + 1..]);
    let body: Vec<Vec<String>> = body
        .iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .take(MAX_ROWS)
        .cloned()
        .collect();
    let fields = fields_of(head, &body);
    if fields.is_empty() {
        return None;
    }
    let columns: Vec<usize> = head
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.trim().is_empty())
        .map(|(c, _)| c)
        .collect();
    let rows = body
        .iter()
        .map(|r| {
            let cell = |c: &usize| r.get(*c).map_or("", |v| v.trim());
            fields
                .iter()
                .zip(&columns)
                .filter(|(_, c)| !cell(c).is_empty())
                .map(|(f, c)| (f.id.clone(), cell(c).to_owned()))
                .collect()
        })
        .collect();
    let table = Table {
        id: "main".to_owned(),
        name: name.trim().to_owned(),
        stock: stock_of(&fields),
        fields,
    };
    Some((plan_for(name, table), rows))
}

/// The first sheet of a workbook that holds anything, as texts: cells as they were typed (a code
/// keeps its leading zeros), formulas as their values, days as `2026-12-25`.
pub fn grid_of(book: &Workbook) -> Option<Vec<Vec<String>>> {
    let (index, sheet) = book
        .sheets
        .iter()
        .enumerate()
        .find(|(_, s)| !s.cells.is_empty())?;
    let (rows, cols) = sheet.extent();
    let text = |r: u32, c: u32| {
        let raw = sheet.get(r, c);
        if raw.starts_with('=') {
            return book.value(index, r, c).text();
        }
        // (the mark of a text that looks like a number)
        if let Some(text) = raw.strip_prefix('\'') {
            return text.to_owned();
        }
        let day = is_date(&sheet.style(r, c).num_fmt);
        let serial = day.then(|| raw.parse().ok()).flatten();
        serial.and_then(excel_date).map_or_else(
            || raw.to_owned(),
            |(y, m, d)| format!("{y:04}-{m:02}-{d:02}"),
        )
    };
    let cols = cols.min(crate::plan::MAX.1 as u32);
    let row = |r| (0..cols).map(|c| text(r, c)).collect();
    Some((0..rows.min(MAX_ROWS as u32 + 50)).map(row).collect())
}

/// The workbook in the bytes of a file (`name` ends in `.csv`: delimited text in the encoding it
/// has, else `.xlsx`); `None`: it holds no sheet that can be read.
pub fn book_from(bytes: &[u8], name: &str) -> Option<Workbook> {
    if !name.to_lowercase().ends_with(".csv") {
        return ultar_office::xlsx::read(bytes).ok();
    }
    let (text, _, _) = ultar_office::code::decode(bytes);
    let mut book = Workbook::new();
    book.sheets = vec![ultar_office::sheet::read_csv(&text)];
    Some(book)
}

/// An app from the first sheet of a workbook that holds anything.
pub fn from_workbook(name: &str, book: &Workbook) -> Option<(Plan, Vec<Row>)> {
    from_grid(name, &grid_of(book)?)
}
