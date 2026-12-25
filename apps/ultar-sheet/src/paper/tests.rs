//! A sheet on paper, read back from the PDF.

use super::*;
use ultar_office::pdf::PdfDoc;

fn job(fill: impl FnOnce(&mut Sheet)) -> Printed {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "Plan".into();
    fill(&mut wb.sheets[0]);
    Printed {
        wb,
        active: 0,
        names: Names::default(),
        title: "Costs".into(),
        lang: Lang::En,
    }
}

fn printed(fill: impl FnOnce(&mut Sheet)) -> PdfDoc {
    PdfDoc::open(pdf(&job(fill)).expect("a PDF")).expect("readable")
}

/// The words of a page without the spaces a viewer puts between glyphs.
fn words(doc: &PdfDoc, page: usize) -> String {
    doc.page_text(page).split_whitespace().collect()
}

/// The word `text` on a page, with its place.
fn word(doc: &PdfDoc, page: usize, text: &str) -> ultar_office::pdf::Word {
    let words: Vec<_> = doc
        .page_lines(page)
        .into_iter()
        .flat_map(|l| l.words)
        .collect();
    let found = words.iter().find(|w| w.text == text);
    let all: Vec<_> = words.iter().map(|w| w.text.as_str()).collect();
    found
        .cloned()
        .unwrap_or_else(|| panic!("{text} not in {all:?}"))
}

#[test]
fn a_small_sheet_stands_upright_on_one_page_with_values_not_formulas() {
    let doc = printed(|s| {
        s.set(0, 0, "Rent");
        s.set(0, 1, "900");
        s.set(1, 0, "Food");
        s.set(1, 1, "350.5");
        s.set(2, 1, "=SUM(B1:B2)");
    });
    assert_eq!((doc.pages(), doc.page_size(0)), (1, A4));
    let text = words(&doc, 0);
    for part in [
        "Rent",
        "900",
        "Food",
        "350.5",
        "1250.5",
        "Costs–Plan",
        "1/1",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains("SUM"), "the result, not the formula");
}

#[test]
fn a_wide_sheet_lies_then_shrinks_then_goes_on_beside_itself() {
    let sheet = |cols: u32| {
        move |s: &mut Sheet| {
            for c in 0..cols {
                s.widths.insert(c, 20.0);
                s.set(0, c, &format!("col{c:02}"));
            }
        }
    };
    let lying = (A4.1, A4.0);
    // 20 characters are about 109 points on paper: four stand, six lie, ten are made smaller
    for (cols, page, pages) in [(4, A4, 1), (6, lying, 1), (10, lying, 1), (16, lying, 3)] {
        let doc = printed(sheet(cols));
        assert_eq!((doc.pages(), doc.page_size(0)), (pages, page), "{cols}");
        let all: String = (0..pages).map(|p| words(&doc, p)).collect();
        for c in 0..cols {
            let name = format!("col{c:02}");
            assert_eq!(all.matches(&name).count(), 1, "{name} of {cols}");
        }
    }
}

#[test]
fn frozen_rows_and_columns_come_back_on_every_page() {
    let doc = printed(|s| {
        (s.frozen_rows, s.frozen_cols) = (1, 1);
        for c in 0..14 {
            s.widths.insert(c, 20.0);
            s.set(0, c, &format!("head{c:02}"));
        }
        for r in 1..80 {
            s.set(r, 0, &format!("name{r:02}"));
        }
    });
    let pages: Vec<String> = (0..doc.pages()).map(|p| words(&doc, p)).collect();
    assert!(pages.len() >= 6, "{} pages", pages.len());
    for (i, text) in pages.iter().enumerate() {
        assert!(text.contains("head00"), "the first column on page {i}");
        assert!(text.contains("name"), "the names on page {i}");
    }
    let rows = pages.iter().filter(|t| t.contains("name42")).count();
    assert_eq!(rows, pages.len() / 3, "each row once on every page across");
}

#[test]
fn a_right_to_left_sheet_starts_at_the_right_edge() {
    let fill = |rtl: bool| {
        move |s: &mut Sheet| {
            s.rtl = rtl;
            s.set(0, 0, "first");
            s.set(0, 1, "42");
        }
    };
    let ltr = printed(fill(false));
    let (a, b) = (word(&ltr, 0, "first"), word(&ltr, 0, "42"));
    assert!(a.x0 < MARGIN + 6.0 && a.x1 < b.x0);
    let rtl = printed(fill(true));
    let (a, b) = (word(&rtl, 0, "first"), word(&rtl, 0, "42"));
    assert!(a.x1 > A4.0 - MARGIN - 6.0 && b.x1 < a.x0);
}

#[test]
fn a_number_that_does_not_fit_is_not_cut_to_another_number() {
    let doc = printed(|s| {
        s.widths.insert(0, 4.0);
        s.set(0, 0, "123456789");
        s.set(1, 0, "a long name");
    });
    let text = words(&doc, 0);
    assert!(text.contains("##") && !text.contains("123"), "{text}");
}

#[test]
fn pages_are_filled_in_order_and_nothing_is_lost() {
    assert_eq!(split(&[4.0, 4.0, 4.0], 0, 10.0), [vec![0, 1], vec![2]]);
    assert_eq!(
        split(&[2.0, 4.0, 4.0, 4.0], 1, 10.0),
        [vec![0, 1, 2], vec![0, 3]]
    );
    // frozen ones that would fill the page are printed once, in their place
    assert_eq!(split(&[8.0, 4.0], 1, 10.0), [vec![0], vec![1]]);
    assert_eq!(split(&[25.0, 1.0], 0, 10.0), [vec![0], vec![1]]);
    // more frozen rows than the sheet has (a file may name any number): no page of empty ones
    assert_eq!(split(&[2.0, 4.0], 5, 100.0), [vec![0, 1]]);
    let empty = printed(|_| {});
    assert_eq!(empty.pages(), 1);
}

#[test]
fn a_cell_behind_the_last_row_is_refused_before_anything_is_laid_out() {
    let far = pdf(&job(|s| s.set(u32::MAX - 2, 0, "x"))).unwrap_err();
    assert_eq!(far.kind(), io::ErrorKind::FileTooLarge);
}
