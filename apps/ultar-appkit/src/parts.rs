//! The catalogue of finished parts. A plan can only name what stands here.

/// Where a part goes and what it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Something the person sees and uses on a screen.
    View,
    /// A small finished function: it computes or changes rows; a screen shows its result or
    /// offers it as a button.
    Function,
    /// A standard document made from the rows (PDF, sheet).
    Document,
}

/// What a part must be given to work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Needs {
    /// Nothing: it stands alone.
    Nothing,
    /// A table.
    Table,
    /// A table and at least one number or money field among the named fields.
    Number,
    /// A table and at least one date field among the named fields.
    Date,
    /// A table that says which field is the stock quantity.
    Stock,
    /// A table and at least one field with fixed choices among the named fields.
    Choice,
}

/// One finished part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    /// Its stable name.
    pub id: &'static str,
    /// What it is.
    pub kind: Kind,
    /// What it must be given.
    pub needs: Needs,
    /// The settings it accepts by name.
    pub params: &'static [&'static str],
    /// What it does, for the helper's model.
    pub about: &'static str,
}

const fn part(
    id: &'static str,
    kind: Kind,
    needs: Needs,
    params: &'static [&'static str],
    about: &'static str,
) -> Part {
    Part {
        id,
        kind,
        needs,
        params,
        about,
    }
}

use Kind::{Document, Function, View};
use Needs::{Choice, Date, Nothing, Number, Stock, Table};

/// Every part of the kit.
pub const PARTS: [Part; 28] = [
    part("table", View, Table, &["sort", "page"], "rows as a table with the named fields as columns; sort by a field, page size"),
    part("list", View, Table, &["sort"], "rows as a list: the first named field as the line, the second below it"),
    part("form", View, Table, &["submit"], "fields to add a row or change the chosen one; checks every field's kind before it saves"),
    part("detail", View, Table, &[], "all named fields of the chosen row, to read"),
    part("search", View, Table, &["hint"], "one field that narrows the rows of the screen while the person types (all text fields)"),
    part("filter", View, Choice, &[], "chips that narrow the rows by a field with fixed choices"),
    part("tiles", View, Table, &["show"], "large numbers at the top: results of functions of this screen (show = their ids, comma separated)"),
    part("chart", View, Number, &["by", "kind"], "bars or a line of a number field, grouped by another field (by); kind = bars or line"),
    part("calendar", View, Date, &[], "rows on the days of a month by a date field"),
    part("tabs", View, Nothing, &["screens"], "tabs that switch between screens (screens = their ids, comma separated)"),
    part("menu", View, Nothing, &["screens"], "the app's menu: one entry per screen (screens = their ids, comma separated)"),
    part("scan", View, Table, &["field"], "reads a barcode or QR code with the camera and chooses the row whose code field holds it"),
    part("note", View, Nothing, &["text"], "a line of explaining text"),
    part("count", Function, Table, &["id"], "the number of rows"),
    part("sum", Function, Number, &["id"], "the sum of a number or money field"),
    part("average", Function, Number, &["id"], "the average of a number or money field"),
    part("low_stock", Function, Stock, &["id"], "the rows whose quantity is at or below their minimum"),
    part("stock_in", Function, Stock, &["label"], "a button: adds an amount to the chosen row's quantity"),
    part("stock_out", Function, Stock, &["label"], "a button: takes an amount from the chosen row's quantity, never below zero"),
    part("stock_value", Function, Stock, &["id", "price"], "quantity times a money field (price), summed over all rows"),
    part("next_number", Function, Table, &["field", "prefix"], "fills a field of a new row with the next running number"),
    part("import_sheet", Function, Table, &[], "a button: adds rows from an .xlsx or .csv file with the same columns"),
    part("export_sheet", Function, Table, &[], "a button: writes the rows to an .xlsx file"),
    part("delete_row", Function, Table, &[], "a button: removes the chosen row after the person confirmed"),
    part("pdf_list", Document, Table, &["title"], "a PDF: title, date, the rows as a table, number of entries and the sums of number fields"),
    part("pdf_stock", Document, Stock, &["title"], "a PDF stock overview: all rows, and the ones to reorder in a second table"),
    part("pdf_row", Document, Table, &["title"], "a PDF sheet of one row: every field with its name (a record, a delivery note)"),
    part("sheet", Document, Table, &[], "the rows as an .xlsx file"),
];

/// The part called `id`.
pub fn find(id: &str) -> Option<&'static Part> {
    PARTS.iter().find(|p| p.id == id)
}

/// The catalogue in words for the helper's model: one line per part.
pub fn describe() -> String {
    let mut out = String::new();
    for p in PARTS {
        let kind = match p.kind {
            View => "view",
            Function => "function",
            Document => "document",
        };
        let needs = match p.needs {
            Nothing => "",
            Table => " (needs a table)",
            Number => " (needs a number field)",
            Date => " (needs a date field)",
            Stock => " (needs a table with a stock quantity)",
            Choice => " (needs a field with choices)",
        };
        out.push_str(&format!(
            "{} [{kind}]{needs}: {}; settings: {}\n",
            p.id,
            p.about,
            if p.params.is_empty() {
                "none".to_owned()
            } else {
                p.params.join(", ")
            }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_have_unique_plain_names_and_say_what_they_do() {
        let mut ids: Vec<&str> = PARTS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PARTS.len());
        for p in PARTS {
            assert!(p.id.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
            assert!(p.about.len() > 15, "{}", p.id);
        }
        assert_eq!(describe().lines().count(), PARTS.len());
        assert!(find("low_stock").is_some() && find("write_code").is_none());
    }
}
