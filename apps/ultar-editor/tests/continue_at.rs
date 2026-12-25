//! "Continue there" (OFFEN-PLAN 6.4): a document handed over from another device opens at the line
//! the person was in there (`files://…#line=N`, as the mesh puts it behind the received file); what
//! is not saved here goes there as a draft.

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

#[test]
fn what_is_not_saved_goes_as_a_draft() {
    let areas = areas("continue-draft");
    std::fs::write(areas.join("documents/letter.txt"), "as saved").unwrap();
    let mut e = editor(Some("files://documents/letter.txt"), &areas);
    let (seen, file) = (e.doc.revision(), e.doc.shared_key());
    e.pasted("changed, ").unwrap();
    assert!(e.doc.dirty() && e.doc.revision() != seen);
    assert_eq!(e.doc.shared_key(), file, "it is still that file's document");
    let (name, bytes) = e.draft().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(
        (name.as_str(), text.as_str()),
        ("letter.txt", "changed, as saved")
    );
    let here = std::fs::read(areas.join("documents/letter.txt")).unwrap();
    assert_eq!(here, b"as saved", "nothing was saved here");
    // a document that was never saved has a name to travel under as well, and no other one's number
    let mut new = editor(None, &areas);
    new.pasted("only an idea").unwrap();
    let (name, bytes) = new.draft().unwrap();
    assert!(name.ends_with(".txt") && name.len() > 4, "{name}");
    assert_eq!(bytes, b"only an idea");
    assert_eq!(new.doc.shared_key(), None);
    assert_ne!(new.doc.revision() >> 32, e.doc.revision() >> 32);
    let _ = std::fs::remove_dir_all(areas);
}
