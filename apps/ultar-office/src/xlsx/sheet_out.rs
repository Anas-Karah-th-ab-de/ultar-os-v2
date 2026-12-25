//! One worksheet part written: view, columns, rows and cells (formulas with their result).

use super::package::Package;
use super::strings::{text_of, Numbers};
use super::styles_out::{s_attr, StyleTables};
use crate::cells::At;
use crate::docx::esc;
use crate::sheet::{cell_name, col_name, exact, Sheet, Value, Workbook};

/// The `<pane>` of a sheet with frozen rows or columns (empty without).
fn pane_xml(sh: &Sheet) -> String {
    if sh.frozen_rows == 0 && sh.frozen_cols == 0 {
        return String::new();
    }
    let corner = cell_name(sh.frozen_rows, sh.frozen_cols);
    let xs = format!(r#" xSplit="{}""#, sh.frozen_cols);
    let ys = format!(r#" ySplit="{}""#, sh.frozen_rows);
    let (active, x, y) = match (sh.frozen_cols > 0, sh.frozen_rows > 0) {
        (true, true) => ("bottomRight", xs, ys),
        (true, false) => ("topRight", xs, String::new()),
        _ => ("bottomLeft", String::new(), ys),
    };
    format!(r#"<pane{x}{y} topLeftCell="{corner}" activePane="{active}" state="frozen"/>"#)
}

/// What Excel knows as an error; it takes a file with any other one for damaged.
const ERRORS: [&str; 6] = ["#DIV/0!", "#N/A", "#NAME?", "#NUM!", "#REF!", "#VALUE!"];

/// The `<c>` of a formula: the formula and its calculated result.
fn formula_cell(rf: &str, sa: &str, f: &str, v: &Value) -> String {
    let (ty, vv) = match v {
        Value::Num(n) if !n.is_finite() => (r#" t="e""#, "#NUM!".into()),
        Value::Num(n) => ("", exact(*n)),
        Value::Bool(b) => (r#" t="b""#, if *b { "1".into() } else { "0".into() }),
        Value::Err(e) if ERRORS.contains(&e.as_str()) => (r#" t="e""#, e.clone()),
        Value::Err(_) => (r#" t="e""#, "#VALUE!".into()),
        Value::Text(x) => (r#" t="str""#, x.clone()),
        Value::Empty => (r#" t="str""#, String::new()),
    };
    format!(
        r#"<c r="{rf}"{sa}{ty}><f>{}</f><v>{}</v></c>"#,
        esc(f),
        esc(&vv)
    )
}

/// The `<c>` of a constant: a number, a truth value or the number of its text.
fn constant_cell<'a>(rf: &str, sa: &str, raw: &'a str, texts: &mut Numbers<'a>) -> String {
    if let Some(text) = text_of(raw) {
        let (number, _) = texts.of(text);
        return format!(r#"<c r="{rf}"{sa} t="s"><v>{number}</v></c>"#);
    }
    match crate::sheet::literal(raw) {
        Value::Bool(b) => format!(r#"<c r="{rf}"{sa} t="b"><v>{}</v></c>"#, b as u8),
        number => {
            let number = number.num().unwrap_or_default();
            format!(r#"<c r="{rf}"{sa}><v>{}</v></c>"#, exact(number))
        }
    }
}

/// The cells of a sheet that stand in its file, row by row: those with a content, and empty ones
/// (`""`) with a look.
fn places(sh: &Sheet) -> impl Iterator<Item = (At, &str)> {
    let (mut cells, mut looks) = (sh.cells.iter().peekable(), sh.styles.keys().peekable());
    std::iter::from_fn(move || {
        let filled = cells.peek().map(|(at, _)| **at);
        if let Some(at) = looks.next_if(|at| filled.is_none_or(|filled| **at < filled)) {
            return Some((*at, ""));
        }
        looks.next_if(|at| Some(**at) == filled);
        cells.next().map(|(at, raw)| (*at, raw.as_str()))
    })
}

/// The `<row` of the row `r`, up to its end.
fn row_tag(r: u32, height: Option<&f32>) -> String {
    let height = height.map(|h| format!(r#" ht="{h}" customHeight="1""#));
    format!(r#"<row r="{}"{}"#, r + 1, height.unwrap_or_default())
}

/// The `<sheetData>` rows of a sheet.
fn write_rows<'a>(
    out: &mut Package,
    (wb, si): (&'a Workbook, usize),
    t: &StyleTables,
    calc: &mut crate::calc::Calc,
    texts: &mut Numbers<'a>,
) -> Result<(), String> {
    let sh = &wb.sheets[si];
    out.text("<sheetData>")?;
    let mut cur_row: Option<u32> = None;
    let mut heights = sh.heights.iter().peekable();
    for ((r, c), raw) in places(sh) {
        if cur_row != Some(r) {
            if cur_row.is_some() {
                out.text("</row>")?;
            }
            // (rows with nothing but a height)
            while let Some((empty, h)) = heights.next_if(|(at, _)| **at < r) {
                out.text(&(row_tag(*empty, Some(h)) + "/>"))?;
            }
            let height = heights.next_if(|(at, _)| **at == r).map(|(_, h)| h);
            out.text(&(row_tag(r, height) + ">"))?;
            cur_row = Some(r);
        }
        let rf = format!("{}{}", col_name(c), r + 1);
        let sa = s_attr(&t.index, &sh.style(r, c));
        out.text(&match raw.strip_prefix('=') {
            _ if raw.is_empty() => format!(r#"<c r="{rf}"{sa}/>"#),
            Some(f) => formula_cell(&rf, &sa, f, &calc.value(wb, si, r, c)),
            None => constant_cell(&rf, &sa, raw, texts),
        })?;
    }
    if cur_row.is_some() {
        out.text("</row>")?;
    }
    for (empty, h) in heights {
        out.text(&(row_tag(*empty, Some(h)) + "/>"))?;
    }
    out.text("</sheetData>")
}

/// Writes the part of the sheet number `si`.
pub(super) fn write_sheet<'a>(
    out: &mut Package,
    (wb, si): (&'a Workbook, usize),
    t: &StyleTables,
    calc: &mut crate::calc::Calc,
    texts: &mut Numbers<'a>,
) -> Result<(), String> {
    out.part(&format!("xl/worksheets/sheet{}.xml", si + 1))?;
    let sh = &wb.sheets[si];
    let (rows, cols) = sh.extent();
    let dim = if rows == 0 {
        "A1".to_string()
    } else {
        format!("A1:{}", cell_name(rows - 1, cols.saturating_sub(1)))
    };
    let view = format!(
        r#"<sheetView workbookViewId="0"{}>{}</sheetView>"#,
        if sh.rtl { r#" rightToLeft="1""# } else { "" },
        pane_xml(sh)
    );
    let mut s = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><dimension ref="{dim}"/><sheetViews>{view}</sheetViews><sheetFormatPr defaultRowHeight="15"/>"#
    );
    if !sh.widths.is_empty() {
        s.push_str("<cols>");
        for (c, w) in &sh.widths {
            s.push_str(&format!(
                r#"<col min="{0}" max="{0}" width="{1}" customWidth="1"/>"#,
                c + 1,
                w
            ));
        }
        s.push_str("</cols>");
    }
    out.text(&s)?;
    write_rows(out, (wb, si), t, calc, texts)?;
    out.text(r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>"#)
}
