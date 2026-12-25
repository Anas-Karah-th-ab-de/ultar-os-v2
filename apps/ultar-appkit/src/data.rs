//! The rows of a table and the small finished functions that work on them.

use crate::plan::{FieldKind, Table};
use std::collections::BTreeMap;
use std::path::Path;
use ultar_i18n::Lang;

/// One row: field id → what the person entered (text, as entered).
pub type Row = BTreeMap<String, String>;

/// A number as people write it: `12`, `12.5`, `12,5`, `1 234,50`, `1.234,50`, `1,234.50`.
pub fn number(text: &str) -> Option<f64> {
    let t: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .collect();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || ".,-+".contains(c)) {
        return None;
    }
    let (dot, comma) = (t.rfind('.'), t.rfind(','));
    let plain = match (dot, comma) {
        // both: the later one is the decimal mark, the other groups thousands
        (Some(d), Some(c)) if c > d => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        // a comma alone is a decimal mark unless it groups thousands (1,234 or 1,234,567)
        (None, Some(c)) if t.matches(',').count() > 1 || t.len() - c == 4 && c > 0 => {
            t.replace(',', "")
        }
        (None, Some(_)) => t.replace(',', "."),
        _ => t,
    };
    plain.parse().ok().filter(|n: &f64| n.is_finite())
}

/// A day as people write it: `2026-12-03`, `03.12.2026`, `03/12/2026` → (year, month, day).
pub fn date(text: &str) -> Option<(i32, u32, u32)> {
    let t = text.trim();
    let parts: Vec<&str> = t.split(['-', '.', '/']).collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };
    let (a, b, c): (i32, u32, i32) = (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
    let (y, m, d) = if t.contains('-') && a > 31 {
        (a, b, u32::try_from(c).ok()?)
    } else {
        (c, b, u32::try_from(a).ok()?)
    };
    ((1000..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d))
        .then_some((y, m, d))
}

/// The words people use in a sheet, by what they mean (`words.txt`: one line per meaning, in the
/// three languages of the system).
pub fn words(meaning: &str) -> Vec<&'static str> {
    const WORDS: &str = include_str!("words.txt");
    let line = WORDS
        .lines()
        .find_map(|l| l.strip_prefix(meaning)?.strip_prefix(':'));
    line.map_or_else(Vec::new, |l| l.split(',').map(str::trim).collect())
}

/// Yes or no in the three languages of the system (an empty cell is a no).
pub fn flag(text: &str) -> Option<bool> {
    let t = text.trim().to_lowercase();
    if words("yes").contains(&t.as_str()) {
        Some(true)
    } else if t.is_empty() || words("no").contains(&t.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// Whether `value` (not empty) fits what `field` holds.
fn fits(field: &crate::plan::Field, value: &str) -> bool {
    match field.kind {
        FieldKind::Text | FieldKind::Code => true,
        FieldKind::Number | FieldKind::Money => number(value).is_some(),
        FieldKind::Date => date(value).is_some(),
        FieldKind::Flag => flag(value).is_some(),
        FieldKind::Choice => field.choices.iter().any(|c| c == value),
    }
}

/// The first field of `table` whose value in `row` is missing (when needed) or does not fit.
pub fn unfit<'a>(table: &'a Table, row: &Row) -> Option<&'a crate::plan::Field> {
    table.fields.iter().find(|f| {
        let value = row.get(&f.id).map_or("", |v| v.trim());
        if value.is_empty() {
            f.required
        } else {
            !fits(f, value)
        }
    })
}

/// Why `row` does not fit `table`, in words (`Ok`: it fits). Unknown fields are refused, empty
/// values are allowed unless the field is required.
pub fn check(table: &Table, row: &Row) -> Result<(), String> {
    if let Some(unknown) = row.keys().find(|k| table.field(k).is_none()) {
        return Err(format!("{} has no field {unknown}", table.id));
    }
    match unfit(table, row) {
        None => Ok(()),
        Some(f) => {
            let value = row.get(&f.id).map_or("", |v| v.trim());
            if value.is_empty() {
                Err(format!("{} is needed", f.name))
            } else {
                Err(format!("{}: {value} does not fit", f.name))
            }
        }
    }
}

fn value(row: &Row, field: &str) -> f64 {
    row.get(field).and_then(|v| number(v)).unwrap_or(0.0)
}

/// The sum of a number field (rows without a number count as 0).
pub fn sum(rows: &[Row], field: &str) -> f64 {
    // (the sum of nothing is -0.0)
    0.0 + rows.iter().map(|r| value(r, field)).sum::<f64>()
}

/// The average of a number field over the rows that hold a number (0 without any).
pub fn average(rows: &[Row], field: &str) -> f64 {
    let held: Vec<f64> = rows
        .iter()
        .filter_map(|r| r.get(field).and_then(|v| number(v)))
        .collect();
    if held.is_empty() {
        0.0
    } else {
        held.iter().sum::<f64>() / held.len() as f64
    }
}

/// The rows whose stock quantity is at or below their minimum (0 without a minimum field).
pub fn low_stock<'a>(table: &Table, rows: &'a [Row]) -> Vec<&'a Row> {
    let Some(stock) = &table.stock else {
        return Vec::new();
    };
    let low = |r: &&Row| {
        value(r, &stock.quantity) <= stock.minimum.as_deref().map_or(0.0, |m| value(r, m))
    };
    rows.iter().filter(low).collect()
}

/// Quantity times the money field `price`, summed over all rows.
pub fn stock_value(table: &Table, rows: &[Row], price: &str) -> f64 {
    let Some(stock) = &table.stock else {
        return 0.0;
    };
    let values = rows
        .iter()
        .map(|r| value(r, &stock.quantity) * value(r, price));
    0.0 + values.sum::<f64>()
}

/// Adds `amount` to the row's stock quantity (negative: takes out); never below zero.
pub fn stock_move(table: &Table, row: &mut Row, amount: f64) -> Result<f64, String> {
    let stock = table.stock.as_ref().ok_or("this table keeps no stock")?;
    let now = value(row, &stock.quantity) + amount;
    if now < 0.0 || !now.is_finite() {
        return Err("there is not that much in stock".to_owned());
    }
    row.insert(stock.quantity.clone(), plain(now));
    Ok(now)
}

/// The rows that hold `text` in any field (case ignored; an empty text keeps all).
pub fn search<'a>(rows: &'a [Row], text: &str) -> Vec<&'a Row> {
    let want = text.trim().to_lowercase();
    rows.iter()
        .filter(|r| want.is_empty() || r.values().any(|v| v.to_lowercase().contains(&want)))
        .collect()
}

/// The next running number of `field`: one above the largest number found after `prefix`.
pub fn next_number(rows: &[Row], field: &str, prefix: &str) -> String {
    let held = rows.iter().filter_map(|r| {
        r.get(field)?
            .strip_prefix(prefix)?
            .trim()
            .parse::<u64>()
            .ok()
    });
    format!("{prefix}{}", held.max().unwrap_or(0) + 1)
}

/// `n` with two decimals, as a person who reads `lang` writes it (`1.234,50`).
pub fn amount(n: f64, lang: Lang) -> String {
    #[allow(clippy::cast_possible_truncation)]
    let hundredths = (n * 100.0).round() as i64;
    ultar_i18n::numbers::format_fixed(hundredths, 2, lang)
}

/// A number without needless decimals (`12`, `12.5`, `0.25`).
pub fn plain(n: f64) -> String {
    let text = format!("{n:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Reads the rows kept in `file` (none when there is no file).
pub fn load(file: &Path) -> Vec<Row> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Keeps `rows` in `file` (written beside it first, then moved over it).
pub fn save(file: &Path, rows: &[Row]) -> bool {
    let part = file.with_extension("part");
    let text = serde_json::to_string_pretty(rows).unwrap_or_default();
    std::fs::write(&part, text).is_ok() && std::fs::rename(&part, file).is_ok()
}
