//! Delimited text (`.csv`, `.tsv`): a sheet read from it, and the values of a sheet as text.

use crate::calc::Calc;
use crate::sheet::{excel_now, Sheet, Workbook};

/// Largest text a sheet is written as. A list the spreadsheet opens has at most half of it (a
/// text in Windows-1256 takes twice as much here); one cell in the last corner of a sheet would
/// give 17 thousand million separators.
pub const MAX_TEXT: usize = 128 << 20;

/// The separator of delimited text (`,` `;` or a tab): the one that is most frequent in the
/// first line.
pub fn separator(text: &str) -> char {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let often = |c: &char| first.matches(*c).count();
    let best = [';', '\t', ','].into_iter().max_by_key(often);
    best.filter(|c| often(c) > 0).unwrap_or(',')
}

/// CSV lesen; Trennzeichen (`,` `;` Tab) wird erkannt.
pub fn read_csv(text: &str) -> Sheet {
    read_csv_within(text, usize::MAX).unwrap_or_default()
}

/// Like [`read_csv`]; `None`: the text holds more than `most` filled cells (it is not read any
/// further then).
pub fn read_csv_within(text: &str, most: usize) -> Option<Sheet> {
    let sep = separator(text);
    let mut sh = Sheet::new("Sheet1");
    let (mut r, mut c) = (0u32, 0u32);
    let mut cur = String::new();
    let (mut quoted, mut row_has) = (false, false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = chars.next() {
        if quoted {
            // (two quotes are one that belongs to the text)
            quoted = x != '"' || chars.next_if_eq(&'"').is_some();
            if quoted {
                cur.push(x);
            }
        } else if x == '\n' || x == '\r' {
            if x == '\r' {
                chars.next_if_eq(&'\n');
            }
            if row_has {
                sh.set(r, c, &cur);
            }
            cur.clear();
            (r, c, row_has) = (r + 1, 0, false);
        } else {
            row_has = true;
            if x == '"' {
                quoted = true;
            } else if x == sep {
                sh.set(r, c, &cur);
                cur.clear();
                c += 1;
            } else {
                cur.push(x);
            }
        }
        if sh.cells.len() > most {
            return None;
        }
    }
    if row_has {
        sh.set(r, c, &cur);
    }
    (sh.cells.len() <= most).then_some(sh)
}

/// Blatt als CSV: von Formeln der Wert, alles andere, wie es in der Zelle steht. `None`: das gäbe
/// mehr Text als [`MAX_TEXT`].
pub fn write_csv(wb: &Workbook, sheet: usize, sep: char) -> Option<String> {
    let Some(sh) = wb.sheets.get(sheet) else {
        return Some(String::new());
    };
    let (rows, cols) = sh.extent();
    // (separators and line ends alone)
    if u64::from(rows) * u64::from(cols) > MAX_TEXT as u64 {
        return None;
    }
    let mut calc = Calc::new(excel_now());
    let mut cells = sh.cells.iter().peekable();
    let mut out = String::new();
    for r in 0..rows {
        for c in 0..cols {
            if c > 0 {
                out.push(sep);
            }
            let Some((_, raw)) = cells.next_if(|(at, _)| **at == (r, c)) else {
                continue;
            };
            if raw.starts_with('=') {
                field(&mut out, &calc.value(wb, sheet, r, c).text(), sep);
            } else {
                field(&mut out, raw.strip_prefix('\'').unwrap_or(raw), sep);
            }
        }
        out.push('\n');
        if out.len() > MAX_TEXT {
            return None;
        }
    }
    Some(out)
}

/// One field, in quotes when it holds what separates fields.
fn field(out: &mut String, text: &str, sep: char) {
    if text.contains([sep, '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&text.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet_refs::{MAX_COLS, MAX_ROWS};

    #[test]
    fn csv() {
        let sh = read_csv("Name;Preis\n\"Brot; frisch\";2,5\nMilch;1\n");
        assert_eq!(sh.get(1, 0), "Brot; frisch");
        assert_eq!(sh.get(2, 1), "1");
        let mut w = Workbook { sheets: vec![sh] };
        w.set_ref(0, "C3", "=B3*3").unwrap();
        let out = write_csv(&w, 0, ',').unwrap();
        assert!(out.contains("Brot; frisch,\"2,5\""));
        assert!(out.contains("Milch,1,3"));
    }

    #[test]
    fn quotes_line_ends_and_empty_fields_are_read() {
        let text = "\u{feff}a,\"b \"\"c\"\"\n2\",,d\r\n\r\n,x\r\"\",\"y\"";
        let sh = read_csv(text);
        let cells = sh.cells.iter();
        let there: Vec<_> = cells.map(|(at, raw)| (*at, &raw[..])).collect();
        let expected = [
            ((0, 0), "a"),
            ((0, 1), "b \"c\"\n2"),
            ((0, 3), "d"),
            ((2, 1), "x"),
            ((3, 1), "y"),
        ];
        assert_eq!(there, expected);
        assert_eq!(separator("a;b,c;d"), ';');
        assert_eq!(separator("abc"), ',');
        // no more than what is asked for, wherever the line ends are
        assert!(read_csv_within("1,2\n3", 3).is_some());
        assert!(read_csv_within("1,2\n3", 2).is_none());
        assert!(read_csv_within("1,2,3,4", 2).is_none());
    }

    /// A list that is opened and saved is the same list: zeros in front, long numbers and small
    /// ones stay as they were written.
    #[test]
    fn what_was_not_touched_is_written_as_it_was() {
        let text = "01067,12345678901234567890,6.626e-34,50%,true\n";
        let w = Workbook {
            sheets: vec![read_csv(text)],
        };
        assert_eq!(write_csv(&w, 0, ',').unwrap(), text);
    }

    /// The balance of a cash book: each line reads the one above it.
    #[test]
    fn a_long_chain_of_formulas_is_written_with_its_values() {
        let mut w = Workbook::new();
        w.sheets[0].set(0, 0, "1");
        for r in 1..1000 {
            w.sheets[0].set(r, 0, &format!("=A{r}+1"));
        }
        let out = write_csv(&w, 0, ',').unwrap();
        assert_eq!(out.lines().last(), Some("1000"));
    }

    #[test]
    fn a_cell_in_the_last_corner_is_refused_not_tried() {
        let mut w = Workbook::new();
        w.sheets[0].set(MAX_ROWS - 1, 0, "last row");
        let out = write_csv(&w, 0, ',').unwrap();
        assert_eq!(out.len(), MAX_ROWS as usize + "last row".len());
        w.sheets[0].set(MAX_ROWS - 1, MAX_COLS - 1, "corner");
        assert_eq!(write_csv(&w, 0, ','), None);
    }
}
