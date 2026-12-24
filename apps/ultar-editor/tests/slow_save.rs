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
use ultar_ui::event::Key;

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
