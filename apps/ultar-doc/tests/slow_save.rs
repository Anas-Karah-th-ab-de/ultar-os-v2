//! Saving through a launcher that takes its time (OFFEN-PLAN 9.15): the window goes on, what is
//! typed meanwhile stays unsaved, closing waits for the save, and giving the changes up for
//! another document does so only when that document comes.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_doc::action::Out;
use ultar_doc::commands::Cmd;
use ultar_doc::dialogs::Ask;
use ultar_doc::state::Doc;
use ultar_doc::App;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::widgets::Label;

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

/// Waits until the file is written: under load that takes longer.
fn written(there: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !there() {
        assert!(Instant::now() < end, "nothing was saved");
        std::thread::sleep(SLOW);
    }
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

/// The text of `key` about the file `name` in the window's language.
fn line(a: &App, key: &str, name: &str) -> String {
    let label = Label::key_with(key, &[("name", name)]);
    label.resolve(a.ui.translator()).into_owned()
}

/// Whether the screen reader finds `wanted` in the window (the status line is one text).
fn shows(a: &mut App, wanted: &str) -> bool {
    let nodes = a.ui.a11y_tree().into_iter().filter_map(|n| n.name);
    let mut texts = nodes.map(|l| l.resolve(a.ui.translator()).into_owned());
    texts.any(|t| t.contains(wanted))
}

/// The turns of the window until its status line says `wanted`.
fn says(a: &mut App, wanted: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    while !shows(a, wanted) {
        assert!(Instant::now() < end, "never said {wanted}");
        std::thread::sleep(Duration::from_millis(5));
        a.poll_saves().unwrap();
    }
}

/// A save that takes its time is told of in the status line; when the window waits for it, the
/// line says so, and what became of it takes its place.
#[test]
fn a_save_that_takes_its_time_is_told_of() {
    let (w, mut a) = opened("doc-tell");
    let saving = line(&a, "doc.saving", "doc.docx");
    w.hold.store(true, Ordering::Relaxed);
    chord(&mut a, 's');
    says(&mut a, &saving);
    type_text(&mut a, "mehr ");
    assert!(
        shows(&mut a, &saving),
        "typing takes the last message away, not this"
    );
    w.hold.store(false, Ordering::Relaxed);
    ended(&mut a);
    let saved = line(&a, "doc.saved", "doc.docx");
    assert!(shows(&mut a, &saved) && !shows(&mut a, &saving));
    chord(&mut a, 's');
    ended(&mut a);
    // the PDF of the document, and the window waits for it
    w.hold.store(true, Ordering::Relaxed);
    a.ask_name(ultar_doc::dialogs::Purpose::Pdf).unwrap();
    a.picked_save(w.kept(), "doc.pdf").unwrap();
    a.close_requested().unwrap();
    let closing = line(&a, "doc.saving.close", "doc.pdf");
    says(&mut a, &closing);
    w.hold.store(false, Ordering::Relaxed);
    ended(&mut a);
    assert!(a.take_out().contains(&Out::Close));
}

/// The save ends between the press and the release: the button does what it says.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_save() {
    let (w, mut a) = opened("doc-held");
    chord(&mut a, 's');
    let undo = a.command_node(Cmd::Undo).unwrap();
    a.ui.layout();
    let (pos, button) = (a.ui.rect(undo).unwrap().center(), PointerButton::Primary);
    a.ui.handle(Event::PointerDown { pos, button });
    written(|| {
        let file = ultar_office::docx::read(&std::fs::read(w.file()).unwrap());
        file.is_ok_and(|doc| doc.to_text().trim() == "neu alt")
    });
    a.poll_saves().unwrap();
    assert!(a.saving(), "it ended, and that waits");
    let actions = a.ui.handle(Event::PointerUp { pos, button }).actions;
    a.actions(actions).unwrap();
    assert_ne!(text(&a, 0), "neu alt");
    ended(&mut a);
    assert!(a.doc.dirty(), "the file has the text of before");
}
