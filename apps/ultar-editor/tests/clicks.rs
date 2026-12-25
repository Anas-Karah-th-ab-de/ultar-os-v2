//! Every button of the editor window, clicked through the widget tree the way the window
//! delivers a click (the pointer events to the text first, then the tree's actions), and
//! the "save changes?" question: after it the editor goes on with what the person asked for (the
//! tab or the window closes). A new document and another file get tabs of their own.

use std::path::PathBuf;
use ultar_editor::app::{Editor, Out};
use ultar_i18n::Lang;
use ultar_textview::Source;
use ultar_ui::event::{Action, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

fn areas(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-editor-clicks-{name}-{}", std::process::id()));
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
    let mut e = Editor::new(ui, doc, areas.to_path_buf()).unwrap();
    e.take_out();
    e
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

/// The button named by the catalog key `name` (the screen reader's tree: what the person sees).
fn button(e: &mut Editor, name: &str) -> NodeId {
    let wanted = Some(Label::key(name));
    e.ui.a11y_tree()
        .into_iter()
        .find(|n| n.name == wanted)
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no button {name}"))
}

/// A click in the middle of the button `name`.
fn click(e: &mut Editor, name: &str) {
    let id = button(e, name);
    e.ui.layout();
    let r = e.ui.rect(id).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let events = [
        Event::PointerMove { pos },
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    ];
    let mut actions: Vec<Action> = Vec::new();
    for ev in events {
        actions.extend(e.ui.handle(ev).actions);
    }
    actions.extend(e.ui.take_actions());
    // as the window: the text sees the pointer first, then the widgets' actions follow
    for ev in events {
        e.pointer(ev).unwrap();
    }
    e.actions(actions).unwrap();
}

fn text(e: &Editor) -> String {
    e.doc.buffer.text.clone()
}

fn asking(e: &Editor) -> bool {
    e.ui.open_dialog_node().is_some()
}

#[test]
fn undo_redo_save_and_new_work_from_their_buttons() {
    let a = areas("bar");
    let mut e = editor(None, &a);
    type_text(&mut e, "سطر");
    assert_eq!(text(&e), "سطر");
    click(&mut e, "editor.undo");
    assert_ne!(text(&e), "سطر", "undo takes the typing back");
    click(&mut e, "editor.redo");
    assert_eq!(text(&e), "سطر", "redo brings it again");
    // a new document has no place yet: "Save" asks for its name
    click(&mut e, "editor.save");
    assert!(asking(&e));
    let field =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(Label::key("editor.name.field")))
            .map(|n| n.id)
            .unwrap();
    e.ui.set_text(field, "ملاحظة.txt").unwrap();
    click(&mut e, "editor.name.ok");
    assert!(!asking(&e));
    assert!(!e.doc.dirty());
    assert_eq!(
        std::fs::read_to_string(a.join("documents/ملاحظة.txt")).unwrap(),
        "سطر"
    );
    // a saved document: "New" gives an empty one without a question
    click(&mut e, "editor.new");
    assert!(!asking(&e));
    assert_eq!(text(&e), "");
    assert_eq!(e.doc.name(), None);
}

#[test]
fn opening_another_file_leaves_the_unsaved_text_in_its_tab() {
    let a = areas("open");
    std::fs::write(a.join("documents/a.txt"), "first\n").unwrap();
    std::fs::write(a.join("documents/b.txt"), "second\n").unwrap();
    let mut e = editor(Some("files://documents/a.txt"), &a);
    type_text(&mut e, "x");
    // Ctrl+O goes to the picker at once: nothing here is replaced
    key(&mut e, Key::Char('o'), true);
    assert!(!asking(&e));
    assert!(e.take_out().contains(&Out::PickOpen));
    assert_eq!(text(&e), "xfirst\n");
    let chosen = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(a.join("documents/b.txt"))
        .unwrap();
    e.picked_open(chosen, "b.txt").unwrap();
    assert_eq!(text(&e), "second\n");
    assert_eq!(e.tab_names(), ["• a.txt", "b.txt"]);
    // the first document is as it was, unsaved, and its file untouched
    key(&mut e, Key::Tab, true);
    assert_eq!(text(&e), "xfirst\n");
    assert!(e.doc.dirty());
    let file = || std::fs::read_to_string(a.join("documents/a.txt")).unwrap();
    assert_eq!(file(), "first\n");
    // its tab asks before it closes: "Cancel" keeps it, "Save" saves it and goes on
    key(&mut e, Key::Char('w'), true);
    assert!(asking(&e));
    click(&mut e, "editor.ask.cancel");
    assert_eq!((text(&e).as_str(), e.tabs()), ("xfirst\n", (2, 0)));
    key(&mut e, Key::Char('w'), true);
    click(&mut e, "editor.ask.save");
    assert!(!asking(&e));
    assert_eq!(file(), "xfirst\n");
    assert_eq!((text(&e).as_str(), e.tabs()), ("second\n", (1, 0)));
    assert!(!e.take_out().contains(&Out::Close), "one is still open");
}

#[test]
fn a_new_document_leaves_the_unnamed_one_in_its_tab_and_that_asks_for_a_name() {
    let a = areas("new");
    let mut e = editor(None, &a);
    type_text(&mut e, "abc");
    click(&mut e, "editor.new");
    assert!(!asking(&e), "nothing is lost, nothing is asked");
    assert_eq!(text(&e), "", "the new document the person asked for");
    assert_eq!(e.doc.name(), None);
    assert_eq!(e.doc.lines(), 1);
    // back in the first one: closing it asks, "Save" asks for its name, then it closes
    key(&mut e, Key::PageUp, true);
    assert_eq!(text(&e), "abc");
    key(&mut e, Key::Char('w'), true);
    assert!(asking(&e));
    click(&mut e, "editor.ask.save");
    assert!(asking(&e), "the name of the unnamed document");
    let field =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(Label::key("editor.name.field")))
            .map(|n| n.id)
            .unwrap();
    e.ui.set_text(field, "abc.txt").unwrap();
    click(&mut e, "editor.name.ok");
    assert!(!asking(&e));
    assert_eq!(
        std::fs::read_to_string(a.join("documents/abc.txt")).unwrap(),
        "abc"
    );
    assert_eq!((text(&e).as_str(), e.tabs()), ("", (1, 0)));
}

#[test]
fn closing_with_changes_saves_or_discards_and_then_closes() {
    let a = areas("close");
    std::fs::write(a.join("documents/b.txt"), "b").unwrap();
    let mut e = editor(Some("files://documents/b.txt"), &a);
    type_text(&mut e, "1");
    e.close_requested().unwrap();
    assert!(!e.take_out().contains(&Out::Close));
    click(&mut e, "editor.ask.save");
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(
        std::fs::read_to_string(a.join("documents/b.txt")).unwrap(),
        "1b"
    );
    let mut e = editor(Some("files://documents/b.txt"), &a);
    type_text(&mut e, "2");
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.discard");
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(
        std::fs::read_to_string(a.join("documents/b.txt")).unwrap(),
        "1b"
    );
}

#[test]
fn a_file_that_cannot_be_saved_says_why_and_stays_unsaved() {
    let a = areas("fail");
    std::fs::write(a.join("documents/c.txt"), "c").unwrap();
    let mut e = editor(Some("files://documents/c.txt"), &a);
    type_text(&mut e, "3");
    // the folder went away while the file was open (a removed stick, another app)
    std::fs::remove_dir_all(a.join("documents")).unwrap();
    key(&mut e, Key::Char('s'), true);
    assert!(e.doc.dirty(), "nothing was saved");
    let status =
        e.ui.a11y_tree()
            .into_iter()
            .filter_map(|n| n.name)
            .map(|l| l.resolve(e.ui.translator()).into_owned())
            .collect::<Vec<_>>()
            .join(" ");
    let why = e.ui.translator().t("editor.reason.missing").into_owned();
    assert!(status.contains(&why), "{status}");
}

#[test]
fn a_file_too_big_or_outside_the_areas_is_refused_and_a_new_document_is_shown() {
    let a = areas("big");
    let big = vec![b'x'; (ultar_editor::doc::MAX_BYTES + 1) as usize];
    std::fs::write(a.join("documents/big.txt"), big).unwrap();
    let (doc, failed) = Editor::open(Some("files://documents/big.txt"), &a);
    assert_eq!(failed, Some(ultar_editor::doc::DocError::TooBig));
    assert_eq!(doc.name(), None, "a new document instead");
    std::fs::remove_file(a.join("documents/big.txt")).unwrap();
    let (doc, failed) = Editor::open(Some("files://documents/../../etc/passwd"), &a);
    assert_eq!(failed, Some(ultar_editor::doc::DocError::Missing));
    assert_eq!(doc.name(), None);
}

#[test]
fn a_click_puts_the_caret_and_dragging_selects() {
    let a = areas("pointer");
    std::fs::write(a.join("documents/p.txt"), "one\nسطر\nthree").unwrap();
    let mut e = editor(Some("files://documents/p.txt"), &a);
    assert_eq!(e.doc.line_col().0, 1, "the caret starts on the first line");
    let area =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| n.name == Some(Label::key("editor.text")))
            .map(|n| n.id)
            .expect("the text");
    let r = e.ui.rect(area).unwrap();
    let low = Point::new(r.x + r.w / 2.0, r.y + r.h - 4.0);
    let high = Point::new(r.x + r.w / 2.0, r.y + 4.0);
    let press = |e: &mut Editor, pos| {
        e.pointer(Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        })
        .unwrap()
    };
    // below the last line: the caret goes to the last line
    press(&mut e, low);
    e.pointer(Event::PointerUp {
        pos: low,
        button: PointerButton::Primary,
    })
    .unwrap();
    assert_eq!(e.doc.line_col().0, 3);
    assert!(e.doc.selection().is_none());
    // dragging up to the first line selects all three lines
    press(&mut e, low);
    e.pointer(Event::PointerMove { pos: high }).unwrap();
    e.pointer(Event::PointerUp {
        pos: high,
        button: PointerButton::Primary,
    })
    .unwrap();
    assert_eq!(e.doc.line_col().0, 1);
    assert!(e.doc.selection().is_some(), "the drag selected");
    assert!(e.text_focused());
}
