//! A file another program wrote while it was open here (11.1): saving asks "overwrite, save a
//! copy, or cancel" instead of overwriting silently; each answer does what it says; without a
//! change from outside nothing is asked. Through the window's own path: keys and clicks.

mod common;

use common::*;
use ultar_editor::app::Out;
use ultar_ui::event::Key;

const URI: &str = "files://documents/a.txt";

/// An editor on `documents/a.txt` ("eins\n") with "x" typed at its start.
fn changed_here(tag: &str) -> (std::path::PathBuf, ultar_editor::app::Editor) {
    let a = areas(tag);
    std::fs::write(a.join("documents/a.txt"), "eins\n").unwrap();
    let mut e = editor(Some(URI), &a);
    type_text(&mut e, "x");
    (a, e)
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn without_a_change_from_outside_saving_asks_nothing() {
    let (a, mut e) = changed_here("none");
    // reading the file elsewhere changes nothing
    let _ = read(&a.join("documents/a.txt"));
    key(&mut e, Key::Char('s'), true);
    assert!(!asking(&e));
    assert_eq!(read(&a.join("documents/a.txt")), "xeins\n");
    // the editor's own save is remembered: the next save asks nothing either
    type_text(&mut e, "y");
    key(&mut e, Key::Char('s'), true);
    assert!(!asking(&e));
    assert!(!e.doc.dirty());
    assert_eq!(read(&a.join("documents/a.txt")), "xyeins\n");
}

#[test]
fn overwrite_writes_over_the_changed_file() {
    let (a, mut e) = changed_here("over");
    let file = a.join("documents/a.txt");
    write_from_outside(&file, "von außen\n");
    key(&mut e, Key::Char('s'), true);
    assert!(
        asking(&e),
        "asks before writing over the other program's text"
    );
    assert!(shown(&mut e).contains("a.txt"), "{}", shown(&mut e));
    assert_eq!(read(&file), "von außen\n", "nothing written yet");
    assert!(e.doc.dirty());
    click(&mut e, "editor.outside.overwrite");
    assert!(!asking(&e));
    assert!(!e.doc.dirty());
    assert_eq!(read(&file), "xeins\n");
    // overwritten is the editor's own version now: saving again asks nothing
    type_text(&mut e, "z");
    key(&mut e, Key::Char('s'), true);
    assert!(!asking(&e));
    assert_eq!(read(&file), "xzeins\n");
}

#[test]
fn a_copy_keeps_the_changed_file_and_the_editor_goes_on_in_the_copy() {
    let (a, mut e) = changed_here("copy");
    let file = a.join("documents/a.txt");
    write_from_outside(&file, "von außen\n");
    key(&mut e, Key::Char('s'), true);
    assert!(asking(&e));
    click(&mut e, "editor.outside.copy");
    assert!(!asking(&e));
    let copy = a.join("documents/a (2).txt");
    assert_eq!(read(&copy), "xeins\n", "the editor's text in the copy");
    assert_eq!(read(&file), "von außen\n", "the other program's text stays");
    assert_eq!(e.doc.name().as_deref(), Some("a (2).txt"));
    assert!(!e.doc.dirty());
    assert!(shown(&mut e).contains("a (2).txt"), "{}", shown(&mut e));
    assert!(e
        .take_out()
        .iter()
        .any(|o| matches!(o, Out::Title(t) if t.contains("a (2).txt"))));
    // later saves go into the copy without a question
    type_text(&mut e, "w");
    key(&mut e, Key::Char('s'), true);
    assert!(!asking(&e));
    assert_eq!(read(&copy), "xweins\n");
    assert_eq!(read(&file), "von außen\n");
}

#[test]
fn cancel_and_escape_save_nothing_and_keep_the_changes() {
    let (a, mut e) = changed_here("cancel");
    let file = a.join("documents/a.txt");
    write_from_outside(&file, "von außen\n");
    key(&mut e, Key::Char('s'), true);
    click(&mut e, "editor.ask.cancel");
    assert!(!asking(&e));
    assert!(e.doc.dirty(), "the changes are still here");
    assert_eq!(read(&file), "von außen\n");
    assert!(!a.join("documents/a (2).txt").exists());
    // asked again on the next save; Escape is the same as cancel
    key(&mut e, Key::Char('s'), true);
    assert!(asking(&e));
    key(&mut e, Key::Escape, false);
    assert!(!asking(&e));
    assert!(e.text_focused(), "the text has the keyboard again");
    assert_eq!(read(&file), "von außen\n");
    assert_eq!(e.doc.buffer.text, "xeins\n");
}

#[test]
fn closing_after_a_change_from_outside_asks_twice_and_then_closes() {
    let (a, mut e) = changed_here("close");
    let file = a.join("documents/a.txt");
    write_from_outside(&file, "von außen\n");
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.save");
    assert!(asking(&e), "the second question: the file changed");
    assert!(!e.take_out().contains(&Out::Close));
    click(&mut e, "editor.outside.overwrite");
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(read(&file), "xeins\n");
}

#[test]
fn a_file_from_the_picker_is_checked_too_and_its_copy_goes_through_the_picker() {
    let a = areas("picked");
    let mut e = editor(None, &a);
    let chosen = a.join("chosen.txt");
    std::fs::write(&chosen, "one\n").unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&chosen)
        .unwrap();
    e.picked_open(file, "chosen.txt").unwrap();
    type_text(&mut e, "x");
    // nothing changed outside: saved into the chosen file without a question
    key(&mut e, Key::Char('s'), true);
    assert!(!asking(&e));
    assert_eq!(read(&chosen), "xone\n");
    // another program writes it: asked; the copy is placed through the picker
    type_text(&mut e, "y");
    write_from_outside(&chosen, "outside\n");
    key(&mut e, Key::Char('s'), true);
    assert!(asking(&e));
    e.take_out();
    click(&mut e, "editor.outside.copy");
    assert!(e
        .take_out()
        .contains(&Out::PickSave("chosen (2).txt".into())));
    let target = a.join("chosen (2).txt");
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .unwrap();
    e.picked_save(made, "chosen (2).txt").unwrap();
    assert_eq!(read(&target), "xyone\n");
    assert_eq!(read(&chosen), "outside\n");
    assert!(!e.doc.dirty());
}

#[test]
fn a_file_replaced_under_its_name_counts_as_changed() {
    let a = areas("replaced");
    let chosen = a.join("chosen.txt");
    std::fs::write(&chosen, "one\n").unwrap();
    let mut e = editor(None, &a);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&chosen)
        .unwrap();
    e.picked_open(file, "chosen.txt").unwrap();
    type_text(&mut e, "x");
    // another program saves through a new file renamed over the old one, same size
    std::fs::write(a.join("other.tmp"), "two\n").unwrap();
    std::fs::rename(a.join("other.tmp"), &chosen).unwrap();
    key(&mut e, Key::Char('s'), true);
    assert!(asking(&e));
    click(&mut e, "editor.ask.cancel");
    assert_eq!(read(&chosen), "two\n");
}

#[test]
fn a_write_protected_file_is_not_overwritten_and_the_reason_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let (a, mut e) = changed_here("protected");
    let file = a.join("documents/a.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o440)).unwrap();
    key(&mut e, Key::Char('s'), true);
    let why = said(&e, "editor.reason.denied");
    assert!(shown(&mut e).contains(&why), "{}", shown(&mut e));
    assert!(e.doc.dirty(), "nothing is lost");
    assert_eq!(read(&file), "eins\n");
}
