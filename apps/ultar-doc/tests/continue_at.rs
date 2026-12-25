//! "Continue there" (OFFEN-PLAN 6.4): a document handed over from another device opens at the block
//! the person was in there (`files://…#b<block>`, as the mesh puts it behind the received file);
//! what is not saved here goes there as a draft.

mod common;

use common::*;
use ultar_doc::state::Doc;
use ultar_doc::App;
use ultar_office::doc::Document;

/// A document of `blocks` paragraphs, saved in the documents.
fn saved(areas: &std::path::Path, blocks: usize) {
    let text: Vec<String> = (0..blocks).map(|n| format!("paragraph {n}")).collect();
    let doc = Doc::from_document(Document::from_text(&text.join("\n")));
    assert_eq!(doc.document.blocks.len(), blocks);
    let bytes = doc.docx_bytes().unwrap();
    std::fs::write(areas.join("documents/letter.docx"), bytes).unwrap();
}

#[test]
fn a_handed_over_document_opens_at_its_block() {
    let a = areas("continue");
    saved(&a, 60);
    let at = |uri: &str| {
        let (doc, failed) = App::open(Some(uri), &a);
        assert!(failed.is_none(), "{uri}");
        doc.cursor.block
    };
    assert_eq!(at("files://documents/letter.docx#b40"), 40);
    // a block it does not have (it was longer there): its last; another app's place: its start
    assert_eq!(at("files://documents/letter.docx#b999"), 59);
    assert_eq!(at("files://documents/letter.docx#line=7"), 0);
    assert_eq!(at("files://documents/letter.docx"), 0);
}

#[test]
fn what_is_not_saved_goes_as_a_draft_with_the_place() {
    let a = areas("draft");
    let mut app = app_text(&a, "hello");
    assert_eq!(app.place(), "files:///#b0", "it lives in no file yet");
    let before = app.doc.revision();
    type_text(&mut app, "x");
    assert!(app.doc.dirty() && app.doc.revision() != before);
    let (name, bytes) = app.draft().unwrap();
    assert!(name.ends_with(".docx"), "{name}");
    let there = a.join("there.docx");
    std::fs::write(&there, bytes).unwrap();
    let there = Doc::open(&there).unwrap();
    assert_eq!(there.item_text(0, None).as_deref(), Some("xhello"));
    assert!(app.doc.dirty(), "nothing was saved here");
    // two documents never have the same number of changes
    assert_ne!(Doc::new().revision(), Doc::new().revision());
}
