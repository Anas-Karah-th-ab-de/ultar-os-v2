//! Whole columns and rows in formulas (`A:A`, `$2:$4`), as Excel files are full of them: they
//! calculate, follow a copy, an inserted and a deleted line, and a change inside them is seen.

use ultar_office::calc::Calc;
use ultar_office::sheet::{Value, Workbook};
use ultar_office::sheet_refs::{delete_refs, insert_refs, move_refs, rename_refs, Axis};

const NOW: f64 = 45_366.75;

fn book() -> Workbook {
    let mut w = Workbook::new();
    w.sheets[0].name = "Daten".into();
    for (cell, raw) in [
        ("A1", "1"),
        ("A2", "2"),
        ("A3", "3"),
        ("B1", "10"),
        ("B2", "20"),
        ("B3", "30"),
        ("Meine Liste!A1", "7"),
        ("Meine Liste!A2", "8"),
        ("Meine Liste!B2", "9"),
    ] {
        let _ = w.set_ref(0, cell, raw);
    }
    w
}

#[test]
fn they_calculate() {
    let w = book();
    for (formula, wanted) in [
        ("SUM(A:A)", "6"),
        ("SUM($A:$B)", "66"),
        ("SUM(b:a)", "66"),
        ("SUM(1:1)", "11"),
        ("SUM($2:3)", "55"),
        ("SUM('Meine Liste'!A:A)", "15"),
        ("SUM('Meine Liste'!2:2)", "17"),
        ("SUMIF(A:A,\">1\",B:B)", "50"),
        ("VLOOKUP(2,A:B,2,FALSE)", "20"),
        ("COUNTA(A:C)", "6"),
        ("SUM(A:A*B:B)", "140"),
        // half of a reference is none
        ("SUM(A:3)", "#NAME?"),
        ("SUM(A:)", "#NAME?"),
        ("SUM(0:1)", "#NAME?"),
    ] {
        let found = w.eval_formula_at(0, formula, NOW).to_string();
        assert_eq!(found, wanted, "{formula}");
    }
    // a number, a comparison and a text are no rows
    assert_eq!(w.eval_formula_at(0, "12+3", NOW), Value::Num(15.0));
    let text = w.eval_formula_at(0, "\"1:3\"", NOW);
    assert_eq!(text, Value::Text("1:3".into()));
}

/// Where one value is asked for it is the one in the formula's own row or column.
#[test]
fn one_value_of_a_column_is_the_one_in_the_same_row() {
    let mut w = book();
    let _ = w.set_ref(0, "D2", "=B:B*2");
    let _ = w.set_ref(0, "D9", "=B:B*2");
    let _ = w.set_ref(0, "B5", "=2:2+1");
    assert_eq!(w.value_at(0, 1, 3, NOW), Value::Num(40.0));
    assert_eq!(w.value_at(0, 8, 3, NOW), Value::Num(0.0));
    assert_eq!(w.value_at(0, 4, 1, NOW), Value::Num(21.0));
}

#[test]
fn they_follow_a_copy_and_the_lines_around_them() {
    for (formula, down, over, wanted) in [
        ("SUM(A:A)", 5, 1, "SUM(B:B)"),
        ("SUM($A:B)", 5, 2, "SUM($A:D)"),
        ("SUM(1:2)", 3, 4, "SUM(4:5)"),
        ("SUM(Daten!$1:2)", 3, 4, "SUM(Daten!$1:5)"),
        ("SUM(B:B)", 0, -2, "SUM(#REF!)"),
        ("\"A:A\"&A1", 1, 1, "\"A:A\"&B2"),
    ] {
        assert_eq!(move_refs(formula, down, over), wanted, "{formula}");
    }
    let insert = |f: &str, axis, at| insert_refs(f, "Daten", "Daten", axis, at, 2);
    assert_eq!(insert("SUM(B:C)", Axis::Cols, 2), "SUM(B:E)");
    assert_eq!(insert("SUM(B:C)", Axis::Rows, 0), "SUM(B:C)");
    assert_eq!(insert("SUM(2:3)", Axis::Rows, 0), "SUM(4:5)");
    assert_eq!(insert("SUM(2:3)", Axis::Cols, 0), "SUM(2:3)");
    let delete = |f: &str, axis, at| delete_refs(f, "Daten", "Daten", axis, at, 1);
    assert_eq!(delete("SUM(B:C)", Axis::Cols, 1), "SUM(B:B)");
    assert_eq!(delete("SUM(B:B)", Axis::Cols, 1), "SUM(#REF!)");
    assert_eq!(delete("SUM(B:B)", Axis::Rows, 1), "SUM(B:B)");
    assert_eq!(delete("SUM($2:4)", Axis::Rows, 0), "SUM($1:3)");
    let renamed = rename_refs("SUM(Daten!A:A)", "Daten", "Lager 1");
    assert_eq!(renamed, "SUM('Lager 1'!A:A)");
}

#[test]
fn a_change_inside_them_is_seen() {
    let mut w = book();
    let _ = w.set_ref(0, "D1", "=SUM(A:A)");
    let _ = w.set_ref(0, "D2", "=SUM(3:3)");
    let mut calc = Calc::new(NOW);
    assert_eq!(calc.value(&w, 0, 0, 3), Value::Num(6.0));
    assert_eq!(calc.value(&w, 0, 1, 3), Value::Num(33.0));
    let _ = w.set_ref(0, "A900", "100");
    let _ = w.set_ref(0, "C3", "1000");
    calc.changed(&[(0, 899, 0), (0, 2, 2)]);
    assert_eq!(calc.value(&w, 0, 0, 3), Value::Num(106.0));
    assert_eq!(calc.value(&w, 0, 1, 3), Value::Num(1033.0));
}
