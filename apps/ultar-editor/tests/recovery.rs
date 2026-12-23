//! Unsaved text comes back (OFFEN-PLAN 11.2): a window that ended without closing leaves a
//! copy, the next start offers it; saving, giving up and closing in order leave none.

mod common;

use common::*;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_editor::app::Editor;
use ultar_ui::event::Key;

const URI: &str = "files://documents/a.txt";

fn at(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// A window with its copies in `areas/data`, as the program starts it.
fn start(uri: Option<&str>, areas: &Path) -> Editor {
    let mut e = editor(uri, areas);
    e.set_recovery(areas.join("data")).unwrap();
    e
}

fn copies(areas: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(areas.join("data")) else {
        return Vec::new();
    };
    dir.filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect()
}

#[test]
fn a_window_that_dies_leaves_its_text_and_the_next_one_offers_it() {
    let a = areas("rec-new");
    let mut e = start(None, &a);
    assert!(!asking(&e));
    type_text(&mut e, "مسودة");
    e.tick(at(0));
    // killed: nothing is closed in order
    drop(e);
    let mut e = start(None, &a);
    assert!(asking(&e));
    click(&mut e, "editor.recover.ok");
    assert_eq!(e.doc.buffer.text, "مسودة");
    assert!(e.doc.dirty(), "restored text is unsaved");
    // dies again before anything was typed: still there
    drop(e);
    let mut e = start(None, &a);
    assert!(asking(&e));
    click(&mut e, "editor.recover.discard");
    assert_eq!(e.doc.buffer.text, "");
    assert!(copies(&a).is_empty());
    drop(e);
    assert!(!asking(&start(None, &a)));
}

#[test]
fn the_copy_of_a_file_is_offered_with_the_file_and_the_file_waits_for_the_save() {
    let a = areas("rec-file");
    let file = a.join("documents/a.txt");
    std::fs::write(&file, "eins\n").unwrap();
    let mut e = start(Some(URI), &a);
    type_text(&mut e, "x");
    e.tick(at(0));
    drop(e);
    // the editor started without a file finds it too, and opens that file
    let mut e = start(None, &a);
    assert!(asking(&e));
    assert!(shown(&mut e).contains("a.txt"), "{}", shown(&mut e));
    // later: Escape keeps the copy for the next start
    key(&mut e, Key::Escape, false);
    assert!(!asking(&e));
    assert_eq!(e.doc.buffer.text, "eins\n");
    drop(e);
    let mut e = start(Some(URI), &a);
    assert!(asking(&e));
    click(&mut e, "editor.recover.ok");
    assert_eq!(e.doc.buffer.text, "xeins\n");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "eins\n");
    // one undo step shows the file's own text again
    key(&mut e, Key::Char('z'), true);
    assert_eq!(e.doc.buffer.text, "eins\n");
    key(&mut e, Key::Char('y'), true);
    key(&mut e, Key::Char('s'), true);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "xeins\n");
    e.tick(at(60));
    assert!(copies(&a).is_empty(), "saved: no copy");
    drop(e);
    assert!(!asking(&start(Some(URI), &a)));
}

#[test]
fn copies_are_written_now_and_then_and_a_close_in_order_leaves_none() {
    let a = areas("rec-time");
    let mut e = start(None, &a);
    e.tick(at(0));
    assert!(copies(&a).is_empty(), "nothing typed, nothing written");
    type_text(&mut e, "a");
    e.tick(at(1));
    let copy = copies(&a).pop().unwrap();
    type_text(&mut e, "b");
    e.tick(at(5));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "a", "too soon");
    e.tick(at(11));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "ab");
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.discard");
    e.closed();
    assert!(copies(&a).is_empty());
}

#[test]
fn a_running_windows_copy_is_not_offered_to_a_second_one() {
    let a = areas("rec-two");
    let mut one = start(None, &a);
    type_text(&mut one, "eins");
    one.tick(at(0));
    let mut two = start(None, &a);
    assert!(!asking(&two), "the first window still has its text");
    type_text(&mut two, "zwei");
    two.tick(at(0));
    assert_eq!(copies(&a).len(), 2, "each window has a copy of its own");
    drop(one);
    drop(two);
    let first = start(None, &a);
    let second = start(None, &a);
    assert!(asking(&first) && asking(&second));
}
