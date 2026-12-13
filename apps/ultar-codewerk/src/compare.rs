//! The judge of a rebuild (WERKSTATT-PLAN §12.3 „gleich“): an output of the original and the
//! same output of the rebuild are equal when they are equal after taking out what may differ –
//! line ends, spaces around values, the form of numbers (`1,50` = `1.5`) and dates
//! (`31.12.2026` = `2026-12-31`), and the columns the order names as ignored (a time stamp,
//! a running number). The program decides, never a model.

/// Largest file compared.
pub const MAX_FILE: u64 = 16 * 1024 * 1024;
/// Most differences listed.
const MAX_DIFFS: usize = 200;

/// A value as it is compared.
fn value(raw: &str) -> String {
    let v = raw.trim().trim_matches('"').trim();
    if let Some(n) = number(v) {
        return format!("{n}");
    }
    date(v).unwrap_or_else(|| v.to_owned())
}

fn number(v: &str) -> Option<f64> {
    if v.is_empty()
        || !v
            .bytes()
            .all(|b| b.is_ascii_digit() || b"+-.,".contains(&b))
    {
        return None;
    }
    let commas = v.matches(',').count();
    let dots = v.matches('.').count();
    let plain = match (commas, dots) {
        (0, _) => v.replace(',', ""),
        (1, 0) => v.replace(',', "."),
        // 1.234,50 or 1,234.50: the last mark is the decimal one
        _ if v.rfind(',') > v.rfind('.') => v.replace('.', "").replace(',', "."),
        _ => v.replace(',', ""),
    };
    plain.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn date(v: &str) -> Option<String> {
    let parts: Vec<&str> = v.split(['.', '-', '/']).collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };
    let n = |s: &str| s.parse::<u32>().ok();
    let (y, m, d) = if a.len() == 4 {
        (n(a)?, n(b)?, n(c)?)
    } else if c.len() == 4 && v.contains('.') {
        (n(c)?, n(b)?, n(a)?)
    } else {
        return None;
    };
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

fn split(line: &str) -> Vec<String> {
    let sep = [';', '\t', ',']
        .into_iter()
        .find(|s| line.contains(*s))
        .unwrap_or(';');
    line.split(sep).map(value).collect()
}

/// The differences between `original` and `rebuild`, as lines for the model; empty: equal.
/// `table`: compare as rows of values (CSV, TSV, text); otherwise line by line. `ignore`
/// names columns (by the header of the first line, or by number from 1), comma-separated.
pub fn differences(original: &str, rebuild: &str, table: bool, ignore: &str) -> Vec<String> {
    let lines = |t: &str| -> Vec<String> {
        t.replace("\r\n", "\n")
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (a, b) = (lines(original), lines(rebuild));
    let header: Vec<String> = a.first().map(|h| split(h)).unwrap_or_default();
    let skip: Vec<usize> = ignore
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| {
            s.parse::<usize>()
                .ok()
                .map(|n| n.saturating_sub(1))
                .or_else(|| header.iter().position(|h| h.eq_ignore_ascii_case(s)))
        })
        .collect();
    let mut out = Vec::new();
    if a.len() != b.len() {
        out.push(format!("lines: original {} / rebuild {}", a.len(), b.len()));
    }
    for (n, (x, y)) in a.iter().zip(&b).enumerate() {
        if out.len() >= MAX_DIFFS {
            break;
        }
        if table {
            let (xs, ys) = (split(x), split(y));
            for col in 0..xs.len().max(ys.len()) {
                if skip.contains(&col) {
                    continue;
                }
                let (p, q) = (
                    xs.get(col).map_or("", String::as_str),
                    ys.get(col).map_or("", String::as_str),
                );
                if p != q {
                    let name = header
                        .get(col)
                        .cloned()
                        .unwrap_or_else(|| format!("column {}", col + 1));
                    out.push(format!(
                        "line {}, {name}: original {p:?} / rebuild {q:?}",
                        n + 1
                    ));
                }
            }
        } else if value(x) != value(y) {
            out.push(format!("line {}: original {x:?} / rebuild {y:?}", n + 1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_and_date_forms_are_equal() {
        let a = "Artikel;Preis;Datum\r\nMilch;1,50;31.12.2026\r\n";
        let b = "Artikel;Preis;Datum\nMilch;1.5;2026-12-31\n";
        assert!(differences(a, b, true, "").is_empty());
        assert_eq!(number("1.234,50"), Some(1234.5));
        assert_eq!(number("1,234.50"), Some(1234.5));
    }

    #[test]
    fn differences_name_line_and_column_and_ignored_columns_are_left_out() {
        let a = "Nr;Artikel;Zeit\n1;Milch;10:00\n";
        let b = "Nr;Artikel;Zeit\n1;Brot;10:05\n";
        let d = differences(a, b, true, "Zeit");
        assert_eq!(
            d,
            vec!["line 2, Artikel: original \"Milch\" / rebuild \"Brot\"".to_owned()]
        );
        assert_eq!(differences(a, "Nr;Artikel;Zeit\n", true, "3").len(), 1);
    }
}
