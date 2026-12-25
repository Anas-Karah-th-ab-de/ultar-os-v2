//! "Continue there" (OFFEN-PLAN 6.4): a document handed over from another device opens at the line
//! the person was in there (`files://…#line=N`, as the mesh puts it behind the received file).

mod common;

use common::{areas, editor};

#[test]
fn a_handed_over_document_opens_at_its_line() {
    let areas = areas("continue");
    let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    std::fs::write(areas.join("documents/letter.txt"), &text).unwrap();
    let mut e = editor(Some("files://documents/letter.txt#line=120"), &areas);
    e.show_caret().unwrap();
    assert_eq!(e.doc.name().as_deref(), Some("letter.txt"));
    assert_eq!(e.doc.line_col(), (120, 1));
    assert!(!e.doc.dirty(), "only looked at");
    // a line the file does not have (it was longer there): its end, not an error
    let e = editor(Some("files://documents/letter.txt#line=9999"), &areas);
    assert_eq!(e.doc.line_col().0, 201);
    // a place another app would name: the document, at its start
    let e = editor(Some("files://documents/letter.txt#b7"), &areas);
    assert_eq!(e.doc.line_col(), (1, 1));
    let _ = std::fs::remove_dir_all(areas);
}
