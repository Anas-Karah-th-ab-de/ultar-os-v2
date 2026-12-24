//! The editor window headless: open a file of an area, type, save, close with changes.

use std::path::PathBuf;
use ultar_editor::app::{Editor, Out};
use ultar_i18n::Lang;
use ultar_textview::Source;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

fn areas(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-editor-win-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("documents")).unwrap();
    d
}

fn editor(uri: Option<&str>, areas: &std::path::Path) -> Editor {
    let ui = Ui::new(
        PaintEnv::new(Lang::Ar, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(800.0, 500.0),
        ultar_editor::i18n::translator(Lang::Ar),
    )
    .unwrap();
    let (doc, failed) = Editor::open(uri, areas);
    assert_eq!(failed, None);
    Editor::new(ui, doc, areas.to_path_buf()).unwrap()
}

fn key(e: &mut Editor, key: Key, ctrl: bool) {
    let modifiers = Modifiers {
        ctrl,
        ..Modifiers::default()
    };
    e.key(Event::Key { key, modifiers }).unwrap();
}

fn type_text(e: &mut Editor, text: &str) {
    for c in text.chars() {
        key(e, if c == ' ' { Key::Space } else { Key::Char(c) }, false);
    }
}

#[test]
fn opens_types_and_saves_a_file_from_files() {
    let a = areas("save");
    std::fs::write(a.join("documents/ملاحظات.txt"), "سطر\n").unwrap();
    let uri = "files://documents/%D9%85%D9%84%D8%A7%D8%AD%D8%B8%D8%A7%D8%AA.txt";
    let mut e = editor(Some(uri), &a);
    assert_eq!(e.doc.lines(), 2);
    assert!(e
        .take_out()
        .iter()
        .any(|o| matches!(o, Out::Title(t) if t.contains("ملاحظات.txt"))));
    key(&mut e, Key::End, true);
    type_text(&mut e, "مرحبا hello");
    assert!(e.doc.dirty());
    key(&mut e, Key::Char('s'), true);
    assert!(!e.doc.dirty());
    assert_eq!(
        std::fs::read_to_string(a.join("documents/ملاحظات.txt")).unwrap(),
        "سطر\nمرحبا hello"
    );
    e.close_requested().unwrap();
    assert!(e.take_out().contains(&Out::Close));
}

#[test]
fn closing_with_changes_asks_and_a_new_document_asks_for_a_name() {
    let a = areas("ask");
    let mut e = editor(None, &a);
    e.take_out();
    type_text(&mut e, "ملاحظة");
    e.close_requested().unwrap();
    assert!(!e.take_out().contains(&Out::Close), "asks first");
    assert!(e.ui.open_dialog_node().is_some());
    assert!(!e.text_focused());
}

#[test]
fn copy_and_paste_go_through_the_window() {
    let a = areas("clip");
    let mut e = editor(None, &a);
    type_text(&mut e, "abc");
    key(&mut e, Key::Char('a'), true);
    key(&mut e, Key::Char('c'), true);
    assert!(e.take_out().contains(&Out::Copy("abc".into())));
    key(&mut e, Key::Char('v'), true);
    assert!(e.take_out().contains(&Out::Paste));
    e.pasted("\nسطر").unwrap();
    assert_eq!(e.doc.lines(), 2);
}

/// Ctrl+Shift+S: "save as".
fn save_as(e: &mut Editor) {
    let modifiers = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    let event = Event::Key {
        key: Key::Char('s'),
        modifiers,
    };
    e.key(event).unwrap();
}

#[test]
fn a_file_from_the_picker_is_edited_in_place_and_save_as_goes_into_the_file_handed_over() {
    let a = areas("pick");
    let mut e = editor(None, &a);
    e.take_out();
    // Ctrl+O asks the window for a file; the answer is an open file and its name
    key(&mut e, Key::Char('o'), true);
    assert!(e.take_out().contains(&Out::PickOpen));
    let chosen = a.join("chosen.txt");
    std::fs::write(&chosen, "one\ntwo\n").unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&chosen);
    e.picked_open(file.unwrap(), "chosen.txt").unwrap();
    assert_eq!(e.doc.lines(), 3);
    assert!(e.doc.path.is_none(), "the editor has no path to it");
    assert!(e
        .take_out()
        .iter()
        .any(|o| matches!(o, Out::Title(t) if t.contains("chosen.txt"))));
    // Ctrl+S saves into the file the person chose, without a question
    type_text(&mut e, "x");
    key(&mut e, Key::Char('s'), true);
    assert!(!e.doc.dirty());
    assert!(e.ui.open_dialog_node().is_none());
    assert_eq!(std::fs::read_to_string(&chosen).unwrap(), "xone\ntwo\n");
    // Ctrl+Shift+S asks where to save, suggesting the name
    type_text(&mut e, "w");
    save_as(&mut e);
    assert!(e.take_out().contains(&Out::PickSave("chosen.txt".into())));
    let target = a.join("made.txt");
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .unwrap();
    e.picked_save(made, "made.txt").unwrap();
    assert!(!e.doc.dirty());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "xwone\ntwo\n");
    assert_eq!(std::fs::read_to_string(&chosen).unwrap(), "xone\ntwo\n");
    // a later Ctrl+S goes into the same file, without a question
    type_text(&mut e, "y");
    key(&mut e, Key::Char('s'), true);
    assert!(!e.doc.dirty());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "xwyone\ntwo\n");
    assert_eq!(std::fs::read_to_string(&chosen).unwrap(), "xone\ntwo\n");
    // with unsaved changes Ctrl+O asks nothing: another file gets a tab of its own
    type_text(&mut e, "z");
    e.take_out();
    key(&mut e, Key::Char('o'), true);
    assert!(e.take_out().contains(&Out::PickOpen));
    let file = std::fs::File::open(&chosen).unwrap();
    e.picked_open(file, "chosen.txt").unwrap();
    assert_eq!(e.tab_names(), ["• made.txt", "chosen.txt"]);
}

#[test]
fn code_is_coloured_by_the_files_kind_and_a_comment_goes_on_over_lines() {
    use ultar_textview::Source;
    use ultar_ui::tokens::ColorRole;
    let a = areas("colours");
    std::fs::write(a.join("documents/a.rs"), "/* eins\nzwei */ fn a() {}\n").unwrap();
    std::fs::write(a.join("documents/a.txt"), "fn a() {}\n").unwrap();
    let mut e = editor(Some("files://documents/a.rs"), &a);
    let comment = |n| (0, n, ColorRole::TextMuted);
    assert_eq!(e.doc.colors(0), vec![comment(7)]);
    let second = e.doc.colors(1);
    assert_eq!(second[0], comment(7));
    assert!(
        second.contains(&(8, 10, ColorRole::AccentText)),
        "{second:?}"
    );
    // the start of the comment is deleted: the next line is no comment any more
    key(&mut e, Key::Delete, false);
    assert!(!e.doc.colors(1).contains(&comment(7)));
    let e = editor(Some("files://documents/a.txt"), &a);
    assert!(e.doc.colors(0).is_empty(), "plain text has the text colour");
}
