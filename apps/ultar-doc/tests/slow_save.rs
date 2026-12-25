//! Saving through a launcher that takes its time (OFFEN-PLAN 9.15): the window goes on, what is
//! typed meanwhile stays unsaved, closing waits for the save, and giving the changes up for
//! another document does so only when that document comes.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::time::{Duration, Instant};
use ultar_doc::action::Out;
use ultar_doc::dialogs::Ask;
use ultar_doc::state::Doc;
use ultar_doc::App;

/// A window on a handed-over file with "alt" in it and "neu " typed before.
fn opened(tag: &str) -> (World, App) {
    let w = World::new(tag);
    let old = Doc::from_document(ultar_office::doc::Document::from_text("alt"));
    std::fs::write(w.file(), old.docx_bytes().unwrap()).unwrap();
    let mut a = app(&areas(tag));
    a.set_picker(true);
    a.picked_doc(w.kept(), "doc.docx").unwrap();
    type_text(&mut a, "neu ");
    a.take_out();
    (w, a)
}

fn read(w: &World) -> String {
    let bytes = std::fs::read(w.file()).unwrap();
    let text = ultar_office::docx::read(&bytes).unwrap().to_text();
    text.trim().to_owned()
}

fn ended(a: &mut App) {
    let end = Instant::now() + Duration::from_secs(20);
    while a.saving() {
        assert!(Instant::now() < end, "the save did not end");
        std::thread::sleep(Duration::from_millis(5));
        a.poll_saves().unwrap();
    }
}

#[test]
fn what_is_typed_while_a_save_runs_stays_unsaved() {
    let (w, mut a) = opened("doc-type");
    let started = Instant::now();
    chord(&mut a, 's');
    assert!(
        started.elapsed() < SLOW,
        "the window waited for the launcher"
    );
    type_text(&mut a, "mehr ");
    ended(&mut a);
    assert_eq!(read(&w), "neu alt");
    assert!(a.doc.dirty());
    chord(&mut a, 's');
    ended(&mut a);
    assert_eq!(read(&w), "neu mehr alt");
    assert!(!a.doc.dirty() && a.ask.is_none());
}

#[test]
fn closing_waits_for_the_save_and_for_a_pdf_being_written() {
    let (w, mut a) = opened("doc-close");
    chord(&mut a, 's');
    a.close_requested().unwrap();
    assert!(a.ask.is_none() && !a.take_out().contains(&Out::Close));
    ended(&mut a);
    assert!(a.take_out().contains(&Out::Close));
    assert_eq!(read(&w), "neu alt");
    // the PDF of a saved document: nothing is unsaved, but the file is not whole yet
    a.ask_name(ultar_doc::dialogs::Purpose::Pdf).unwrap();
    a.picked_save(w.kept(), "doc.pdf").unwrap();
    assert!(a.saving());
    a.close_requested().unwrap();
    assert!(!a.take_out().contains(&Out::Close), "the PDF would be lost");
    ended(&mut a);
    assert!(a.take_out().contains(&Out::Close));
    assert!(std::fs::read(w.file()).unwrap().starts_with(b"%PDF"));
}

#[test]
fn changes_given_up_for_another_document_stay_when_none_is_chosen() {
    let (_w, mut a) = opened("doc-cancel");
    chord(&mut a, 'o');
    assert!(matches!(a.ask, Some(Ask::Unsaved { .. })));
    let discard = a.nodes.discard.expect("don't save");
    click(&mut a, discard);
    assert!(a.take_out().contains(&Out::PickEdit));
    // the person closed the picker without a choice: no answer comes
    assert!(a.doc.dirty(), "the text is still unsaved");
    a.close_requested().unwrap();
    assert!(
        matches!(a.ask, Some(Ask::Unsaved { .. })),
        "and asked about"
    );
}
