//! What a part of a formula gives: one value, or a block of them (`A1:A9`, `A1:A9*B1:B9`).
//! Where a formula asks for many values (`SUM`, `MAX` …), arithmetic, comparisons and `IF` go
//! through a block place by place – what Excel calls an array formula; where it asks for one,
//! the calculator takes the cell in the formula's own row or column.

use crate::sheet::Value;
use std::collections::BTreeMap;

/// Most places of a block that a formula calculates with one by one: four columns down to the
/// last row. A sheet may have four thousand times as many, and one cell in its last corner makes
/// `A1:XFD1048576` that large.
pub(crate) const MOST: u64 = 1 << 22;

/// A place on a sheet: row, column.
type At = (u32, u32);

/// How many cells the rectangle from `from` to `to` has.
pub(crate) fn area(from: At, to: At) -> u64 {
    let long = |from: u32, to: u32| u64::from(to.saturating_sub(from)) + 1;
    long(from.0, to.0) * long(from.1, to.1)
}

/// The value of a formula with a block of more than [`MOST`] places (Excel before 2007 said the
/// same to a formula over whole columns).
pub(crate) fn too_large() -> Value {
    Value::Err("#NUM!".into())
}

/// What `cells` has in the rectangle from `from` to `to`, row by row. The empty places cost
/// nothing, however large the rectangle is.
pub(crate) fn used<T>(
    cells: &BTreeMap<At, T>,
    from: At,
    to: At,
) -> impl Iterator<Item = (At, &T)> + '_ {
    let mut at = from;
    std::iter::from_fn(move || loop {
        let (&(r, c), held) = cells.range(at..).next()?;
        if r > to.0 {
            return None;
        }
        if c < from.1 {
            at = (r, from.1);
        } else if c > to.1 {
            at = (r + 1, from.1);
        } else {
            at = (r, c + 1);
            return Some(((r, c), held));
        }
    })
}

/// One value, or a block of rows and columns.
pub(crate) enum Arg {
    One(Value),
    Range(Vec<Vec<Value>>),
}

impl Arg {
    /// Every value, row by row.
    pub fn flat(&self) -> Vec<Value> {
        match self {
            Arg::One(v) => vec![v.clone()],
            Arg::Range(rows) => rows.iter().flatten().cloned().collect(),
        }
    }

    /// Rows and columns.
    pub fn size(&self) -> (usize, usize) {
        match self {
            Arg::One(_) => (1, 1),
            Arg::Range(rows) => (
                rows.len(),
                rows.iter().map(Vec::len).max().unwrap_or_default(),
            ),
        }
    }

    /// The value at a place. One value, a single row and a single column stand for every place
    /// beside them; outside a block there is nothing to calculate with.
    fn at(&self, r: usize, c: usize) -> Value {
        let rows = match self {
            Arg::One(v) => return v.clone(),
            Arg::Range(rows) => rows,
        };
        let row = rows.get(if rows.len() == 1 { 0 } else { r });
        let cell = row.and_then(|row| row.get(if row.len() == 1 { 0 } else { c }));
        cell.cloned().unwrap_or_else(|| Value::Err("#N/A".into()))
    }

    /// `f` of the values at the same place of all `parts`, for every place.
    pub fn each(parts: &[Arg], f: impl Fn(&[Value]) -> Value) -> Arg {
        let at = |r, c| f(&parts.iter().map(|part| part.at(r, c)).collect::<Vec<_>>());
        if parts.iter().all(|part| matches!(part, Arg::One(_))) {
            return Arg::One(at(0, 0));
        }
        let larger = |a: (usize, usize), b: (usize, usize)| (a.0.max(b.0), a.1.max(b.1));
        let (rows, cols) = parts.iter().map(Arg::size).fold((0, 0), larger);
        // (a long column beside a wide row: a place for every pair)
        if rows as u64 * cols as u64 > MOST {
            return Arg::One(too_large());
        }
        let row = |r| (0..cols).map(|c| at(r, c)).collect();
        Arg::Range((0..rows).map(row).collect())
    }
}

/// `SUMPRODUCT`: the products at the same place of all blocks, added up. What is no number
/// counts as 0, as in Excel; blocks of different sizes are an error.
pub(crate) fn sum_of_products(parts: &[Arg]) -> Value {
    let size = parts.first().map(Arg::size);
    if parts.iter().any(|part| Some(part.size()) != size) {
        return Value::Err("#VALUE!".into());
    }
    let products = Arg::each(parts, |values| {
        let mut product = 1.0;
        for value in values {
            product *= match value {
                Value::Num(n) => *n,
                Value::Err(_) => return value.clone(),
                _ => 0.0,
            };
        }
        Value::Num(product)
    });
    let mut sum = 0.0;
    for value in products.flat() {
        match value {
            Value::Num(n) => sum += n,
            error => return error,
        }
    }
    Value::Num(sum)
}

#[cfg(test)]
mod tests {
    use crate::sheet::Workbook;

    /// A sheet with 1, 2, 3 in A, 10, 20, 30 in B and x, y, x in C.
    fn sheet() -> Workbook {
        let mut wb = Workbook::new();
        for (r, (n, word)) in [(1, "x"), (2, "y"), (3, "x")].into_iter().enumerate() {
            let r = r as u32;
            wb.sheets[0].set(r, 0, &n.to_string());
            wb.sheets[0].set(r, 1, &(n * 10).to_string());
            wb.sheets[0].set(r, 2, word);
        }
        wb
    }

    fn all(cases: &[(&str, &str)]) {
        let wb = sheet();
        for (formula, wanted) in cases {
            let found = wb.eval_formula_at(0, formula, 0.0).to_string();
            assert_eq!(found, *wanted, "{formula}");
        }
    }

    #[test]
    fn a_function_over_many_values_calculates_place_by_place() {
        all(&[
            ("SUM(A1:A3*B1:B3)", "140"),
            ("SUM(-A1:A3)", "-6"),
            ("SUM(A1:A3*2+1)", "15"),
            ("MAX(A1:A3^2)", "9"),
            ("SUM((C1:C3=\"x\")*B1:B3)", "40"),
            ("SUM(IF(A1:A3>1,B1:B3,0))", "50"),
            ("MAX(IF(C1:C3=\"x\",A1:A3))", "3"),
            // a single row or column goes along every column or row of the other block
            ("SUM(A1:B3*A1:A3)", "154"),
            // blocks of different heights: the place without a partner has no value
            ("SUM(A1:A3*B1:B2)", "#N/A"),
            ("SUM(IF(TRUE,A1:A3))", "6"),
            ("SUM(IF(FALSE,A1:A3))", "0"),
        ]);
    }

    #[test]
    fn products_are_added_up() {
        all(&[
            ("SUMPRODUCT(A1:A3,B1:B3)", "140"),
            ("SUMPRODUCT(A1:A3)", "6"),
            ("SUMPRODUCT((C1:C3=\"x\")*(A1:A3>1)*B1:B3)", "30"),
            // (words count as 0, a truth value too)
            ("SUMPRODUCT(A1:A3,C1:C3)", "0"),
            ("SUMPRODUCT(C1:C3=\"x\",A1:A3)", "0"),
            ("SUMPRODUCT(A1:A3,B1:B2)", "#VALUE!"),
            ("SUMPRODUCT(A1:A3/0,B1:B3)", "#DIV/0!"),
        ]);
    }

    /// Cells behind the last used one count, too: they are empty, not absent.
    #[test]
    fn a_range_may_be_longer_than_the_sheet() {
        all(&[
            ("COUNTBLANK(A1:A10)", "7"),
            ("SUM(A1:A10*B2:B11)", "80"),
            ("SUM(A:A*B:B)", "140"),
            ("COUNTA(A:C)", "9"),
        ]);
    }
}
