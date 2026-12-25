//! Saving through a launcher that takes its time (OFFEN-PLAN 9.15): the window goes on, nothing
//! typed meanwhile is lost or counted as saved, and closing waits for the save instead of
//! asking – once.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_editor::app::{Editor, Out};
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::widgets::Label;

fn opened(tag: &str) -> (World, Editor) {
    let w = World::new(tag);
    let mut e = editor(None, &areas(tag));
    e.picked_open(w.kept(), "doc.txt").unwrap();
    type_text(&mut e, "x");
    e.take_out();
    (w, e)
}

fn read(w: &World) -> String {
    std::fs::read_to_string(w.file()).unwrap()
}

/// Waits until the file is written: under load that takes longer.
fn written(there: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !there() {
        assert!(Instant::now() < end, "nothing was saved");
        std::thread::sleep(SLOW);
    }
}

/// The turns of the window until the save has ended.
fn ended(e: &mut Editor) {
    let end = Instant::now() + Duration::from_secs(20);
    while e.saving() {
        assert!(Instant::now() < end, "the save did not end");
        std::thread::sleep(Duration::from_millis(5));
        e.poll_save().unwrap();
    }
}

#[test]
fn what_is_typed_while_a_save_runs_stays_unsaved_and_is_saved_next() {
    let (w, mut e) = opened("ed-type");
    let started = Instant::now();
    key(&mut e, Key::Char('s'), true);
    type_text(&mut e, "y");
    assert!(
        started.elapsed() < SLOW,
        "the window waited for the launcher"
    );
    assert!(e.saving() && e.doc.dirty());
    ended(&mut e);
    assert_eq!(read(&w), "xold");
    assert!(e.doc.dirty() && e.title().starts_with('•'));
    // saved again while the next save runs: the latest text ends up in the file
    key(&mut e, Key::Char('s'), true);
    type_text(&mut e, "z");
    key(&mut e, Key::Char('s'), true);
    ended(&mut e);
    assert_eq!(read(&w), "xyzold");
    assert!(!e.doc.dirty() && !e.title().starts_with('•') && !asking(&e));
}

#[test]
fn closing_while_a_save_runs_waits_for_it_and_asks_only_when_asked_again() {
    let (w, mut e) = opened("ed-close");
    key(&mut e, Key::Char('s'), true);
    e.close_requested().unwrap();
    assert!(!asking(&e) && !e.take_out().contains(&Out::Close));
    ended(&mut e);
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(read(&w), "xold");
    // a person who does not want to wait is asked; the end of the save answers it
    type_text(&mut e, "y");
    key(&mut e, Key::Char('s'), true);
    e.close_requested().unwrap();
    e.close_requested().unwrap();
    assert!(asking(&e));
    ended(&mut e);
    assert!(!asking(&e) && e.take_out().contains(&Out::Close));
}

#[test]
fn a_failed_save_keeps_the_window_and_the_text() {
    let (w, mut e) = opened("ed-fail");
    w.lose.store(true, Ordering::Relaxed);
    key(&mut e, Key::Char('s'), true);
    e.close_requested().unwrap();
    ended(&mut e);
    assert!(!e.take_out().contains(&Out::Close), "nothing was confirmed");
    assert!(e.doc.dirty());
    // the launcher answers again: the same file takes the text
    w.lose.store(false, Ordering::Relaxed);
    type_text(&mut e, "y");
    key(&mut e, Key::Char('s'), true);
    ended(&mut e);
    assert_eq!(read(&w), "xyold");
    assert!(!e.doc.dirty());
}

#[test]
fn a_save_goes_on_while_another_tab_is_shown_and_the_window_waits_for_it() {
    let (w, mut e) = opened("ed-tabs");
    let settle = |e: &mut Editor| {
        ended(e);
        e.tab_names()
    };
    // saved, and on to another document at once: what is typed there has nothing to do with it
    key(&mut e, Key::Char('s'), true);
    key(&mut e, Key::Char('t'), true);
    type_text(&mut e, "neu");
    assert!(e.saving() && e.tab_names()[0].starts_with('•'));
    assert_eq!(settle(&mut e), ["doc.txt", "• مستند جديد"]);
    assert_eq!(
        (read(&w).as_str(), e.doc.buffer.text.as_str()),
        ("xold", "neu")
    );
    let said = shown(&mut e);
    assert!(said.contains("«\u{2068}doc.txt\u{2069}»"), "{said}");
    // closing its tab meanwhile waits for the save, asks nothing and leaves the other shown
    key(&mut e, Key::Tab, true);
    type_text(&mut e, "y");
    key(&mut e, Key::Char('s'), true);
    key(&mut e, Key::Tab, true);
    let close = e.ui.a11y_tree().into_iter().find(|n| {
        let name = n.name.as_ref().map(|l| l.resolve(e.ui.translator()));
        name.is_some_and(|n| n.starts_with("إغلاق «") && n.contains("doc.txt"))
    });
    click_node(&mut e, close.unwrap().id);
    assert!(!asking(&e) && e.tabs() == (2, 1));
    assert_eq!(settle(&mut e), ["• مستند جديد"]);
    assert_eq!(read(&w), "xyold");
    // the window: the save in the other tab ends first, only the rest is asked about
    e.picked_open(w.kept(), "doc.txt").unwrap();
    type_text(&mut e, "z");
    key(&mut e, Key::Char('s'), true);
    key(&mut e, Key::Tab, true);
    e.take_out();
    e.close_requested().unwrap();
    assert!(asking(&e), "the new document is unsaved");
    click(&mut e, "editor.ask.discard");
    assert!(
        !e.take_out().contains(&Out::Close),
        "the other one is being saved"
    );
    ended(&mut e);
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(read(&w), "zxyold");
}

#[test]
fn a_save_that_fails_behind_another_tab_is_said_and_stays_unsaved() {
    let (w, mut e) = opened("ed-tabs-fail");
    w.lose.store(true, Ordering::Relaxed);
    key(&mut e, Key::Char('s'), true);
    key(&mut e, Key::Char('t'), true);
    e.close_requested().unwrap();
    ended(&mut e);
    assert!(!e.take_out().contains(&Out::Close), "nothing was confirmed");
    assert!(e.tab_names()[0].starts_with('•'), "{:?}", e.tab_names());
    let why = said(&e, "editor.reason.denied");
    assert!(shown(&mut e).contains(&why), "{}", shown(&mut e));
}

/// The text of `key` about `name` in the window's language.
fn line(e: &Editor, key: &str, name: &str) -> String {
    let label = Label::key_with(key, &[("name", name)]);
    label.resolve(e.ui.translator()).into_owned()
}

/// The turns of the window until its status line says `wanted`.
fn says(e: &mut Editor, wanted: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    while !shown(e).contains(wanted) {
        assert!(Instant::now() < end, "never said {wanted}: {}", shown(e));
        std::thread::sleep(Duration::from_millis(5));
        e.poll_save().unwrap();
    }
}

/// A save that takes its time is told of in the status line, also behind another tab and when the
/// window waits for it; what became of it takes the place of that line.
#[test]
fn a_save_that_takes_its_time_is_told_of() {
    let (w, mut e) = opened("ed-tell");
    w.hold.store(true, Ordering::Relaxed);
    key(&mut e, Key::Char('s'), true);
    let saving = line(&e, "editor.saving", "doc.txt");
    says(&mut e, &saving);
    shot(&mut e, "editor-saving");
    // behind another tab as well
    key(&mut e, Key::Char('t'), true);
    assert!(shown(&mut e).contains(&saving), "{}", shown(&mut e));
    // closing waits for the save: the line says why nothing happens yet
    e.close_requested().unwrap();
    let closing = line(&e, "editor.saving.close", "doc.txt");
    says(&mut e, &closing);
    shot(&mut e, "editor-saving-close");
    w.hold.store(false, Ordering::Relaxed);
    ended(&mut e);
    let after = shown(&mut e);
    assert!(
        !after.contains(&closing) && !after.contains(&saving),
        "{after}"
    );
    assert!(
        after.contains(&line(&e, "editor.saved", "doc.txt")),
        "{after}"
    );
}

/// Two documents being written are counted, not named.
#[test]
fn several_saves_at_once_are_counted() {
    let ((a, mut e), b) = (opened("ed-tell-a"), World::new("ed-tell-b"));
    a.hold.store(true, Ordering::Relaxed);
    b.hold.store(true, Ordering::Relaxed);
    key(&mut e, Key::Char('s'), true);
    e.picked_open(b.kept(), "b.txt").unwrap();
    type_text(&mut e, "x");
    key(&mut e, Key::Char('s'), true);
    let two = Label::key_with("editor.saving.many", &[("count", "2")]);
    let two = two.resolve(e.ui.translator()).into_owned();
    says(&mut e, &two);
    a.hold.store(false, Ordering::Relaxed);
    let last = line(&e, "editor.saving", "b.txt");
    says(&mut e, &last);
    b.hold.store(false, Ordering::Relaxed);
    ended(&mut e);
    assert!(!e.tab_names().iter().any(|t| t.starts_with('•')));
}

/// The save ends between the press and the release: the button does what it says, and then the
/// window says that it was saved.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_save() {
    let (w, mut e) = opened("ed-held");
    key(&mut e, Key::Char('s'), true);
    let undo = node(&mut e, "editor.undo");
    e.ui.layout();
    let (pos, button) = (e.ui.rect(undo).unwrap().center(), PointerButton::Primary);
    e.ui.handle(Event::PointerDown { pos, button });
    written(|| read(&w) == "xold");
    e.poll_save().unwrap();
    assert!(e.saving(), "it ended, and that waits");
    let actions = e.ui.handle(Event::PointerUp { pos, button }).actions;
    e.actions(actions).unwrap();
    assert_eq!(e.doc.buffer.text, "old");
    ended(&mut e);
    assert!(e.doc.dirty(), "the file has the text of before");
}
