//! Tabs and session (OFFEN-PLAN 11.2, board EditorTabs): several documents in one window, each
//! with its own text, undo, place and copy; what is unsaved is asked about and never lost; the
//! next start brings back the files, the places in them and the unsaved text.

mod common;

use common::*;
use std::fs::{File, OpenOptions};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_editor::app::{Editor, Out, MAX_TABS};
use ultar_i18n::Lang;
use ultar_ui::event::{Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

/// `documents/<name>` with `text`.
fn file(areas: &Path, name: &str, text: &str) {
    std::fs::write(areas.join("documents").join(name), text).unwrap();
}

fn read(areas: &Path, name: &str) -> String {
    std::fs::read_to_string(areas.join("documents").join(name)).unwrap()
}

/// The person chose `documents/<name>` in the picker: the file open, no path.
fn chosen(areas: &Path, name: &str) -> File {
    let path = areas.join("documents").join(name);
    let mut options = OpenOptions::new();
    options.read(true).write(true).open(path).unwrap()
}

/// A window as the program starts it, with the app's own data in `areas/data`.
fn start(uri: Option<&str>, areas: &Path) -> Editor {
    let mut e = editor(uri, areas);
    e.restore(&areas.join("data"), uri.is_some()).unwrap();
    e
}

/// The turns of the window until the places of handed-over files are known and written.
fn settled(e: &mut Editor) {
    let end = Instant::now() + Duration::from_secs(20);
    while e.doc.whereabouts().is_none() {
        assert!(Instant::now() < end, "the file was not found");
        std::thread::sleep(Duration::from_millis(5));
    }
    e.tick(Duration::MAX);
}

#[test]
fn every_document_keeps_its_text_undo_and_place_in_its_tab() {
    let a = areas("tab-own");
    let long: String = (1..=300).map(|n| format!("Zeile {n}\n")).collect();
    file(&a, "lang.txt", &long);
    file(&a, "b.txt", "zwei\n");
    let mut e = editor(Some("files://documents/lang.txt#line=200"), &a);
    e.show_caret().unwrap();
    type_text(&mut e, "x");
    let seen = e.first_line();
    assert!(seen > 100, "scrolled to the line: {seen}");
    e.picked_open(chosen(&a, "b.txt"), "b.txt").unwrap();
    assert_eq!((e.doc.line_col(), e.first_line()), ((1, 1), 0));
    assert!(!e.doc.buffer.can_undo(), "nothing was typed here");
    click(&mut e, "editor.tab.new");
    type_text(&mut e, "drei");
    assert_eq!(e.tab_names(), ["• lang.txt", "b.txt", "• مستند جديد"]);
    // round the corner to the first one: caret, undo and what is seen are as they were
    key(&mut e, Key::Tab, true);
    assert_eq!(e.tabs(), (3, 0));
    assert_eq!((e.doc.line_col(), e.first_line()), ((200, 2), seen));
    key(&mut e, Key::Char('z'), true);
    assert_eq!(e.doc.buffer.text, long);
    key(&mut e, Key::PageUp, true);
    assert_eq!((e.doc.buffer.text.as_str(), e.tabs()), ("drei", (3, 2)));
    // the title names the shown one
    assert!(e.title().starts_with("• مستند جديد"), "{}", e.title());
}

#[test]
fn a_file_that_is_open_is_shown_and_not_opened_twice() {
    let a = areas("tab-twice");
    file(&a, "a.txt", "eins");
    let mut e = editor(Some("files://documents/a.txt"), &a);
    type_text(&mut e, "x");
    click(&mut e, "editor.tab.new");
    type_text(&mut e, "neu");
    e.picked_open(chosen(&a, "a.txt"), "a.txt").unwrap();
    assert_eq!(e.tabs(), (2, 0));
    assert_eq!(e.doc.buffer.text, "xeins", "the unsaved text, not the file");
}

#[test]
fn the_buttons_of_the_strip_show_close_and_list_the_tabs() {
    let a = areas("tab-strip");
    let mut e = editor(None, &a);
    for n in 1..=12 {
        let name = format!("ein recht langer Name {n:02}.txt");
        file(&a, &name, &n.to_string());
        e.picked_open(chosen(&a, &name), &name).unwrap();
    }
    assert_eq!(e.tabs(), (12, 11), "the empty document gave its tab");
    let closes = |e: &mut Editor| {
        let tree = e.ui.a11y_tree();
        let tr = e.ui.translator();
        tree.into_iter()
            .filter_map(|n| Some((n.id, n.name?.resolve(tr).into_owned())))
            .filter(|(_, name)| name.starts_with("إغلاق «"))
            .collect::<Vec<_>>()
    };
    // no room for all: the shown one is in sight, "All tabs" has every one
    let seen = closes(&mut e);
    assert!(
        seen.len() < 12 && seen.last().unwrap().1.contains("12.txt"),
        "{seen:?}"
    );
    let strip = 900.0;
    for (id, name) in &seen {
        let r = e.ui.rect(*id).unwrap();
        assert!(
            r.x >= 0.0 && r.x + r.w <= strip,
            "{name} at {r:?} of {seen:?}"
        );
    }
    click(&mut e, "editor.tab.all");
    assert!(e.ui.menu_owner().is_some());
    for _ in 0..3 {
        key(&mut e, Key::ArrowDown, false);
    }
    key(&mut e, Key::Enter, false);
    assert_eq!(e.tabs().0, 12);
    assert!(e.tabs().1 < 11, "another one was chosen: {:?}", e.tabs());
    let shown = e.doc.name().unwrap();
    assert!(closes(&mut e).iter().any(|(_, n)| n.contains(&shown)));
    // a wider window has room for more
    let few = closes(&mut e).len();
    e.ui.set_size(Size::new(1900.0, 560.0)).unwrap();
    e.rebuild().unwrap();
    assert!(closes(&mut e).len() > few);
    // the close button of a tab that is not shown takes that one away
    let (id, name) = closes(&mut e)
        .into_iter()
        .find(|(_, n)| !n.contains(&shown))
        .unwrap();
    click_node(&mut e, id);
    assert_eq!(e.tabs().0, 11);
    assert_eq!(e.doc.name().unwrap(), shown);
    assert!(!e.tab_names().iter().any(|n| name.contains(n.as_str())));
}

#[test]
fn closing_the_window_asks_once_for_all_and_saves_each_in_its_way() {
    let a = areas("tab-all");
    file(&a, "a.txt", "eins");
    file(&a, "b.txt", "zwei");
    let mut e = editor(Some("files://documents/a.txt"), &a);
    type_text(&mut e, "x");
    e.picked_open(chosen(&a, "b.txt"), "b.txt").unwrap();
    type_text(&mut e, "y");
    click(&mut e, "editor.tab.new");
    type_text(&mut e, "neu");
    key(&mut e, Key::Tab, true);
    e.take_out();
    e.close_requested().unwrap();
    assert!(asking(&e));
    let question = shown(&mut e);
    let names = ["a.txt", "b.txt", "مستند جديد"];
    assert!(names.iter().all(|n| question.contains(n)), "{question}");
    // taken back: everything stays as it was
    click(&mut e, "editor.ask.cancel");
    assert_eq!(
        e.tab_names().iter().filter(|n| n.starts_with('•')).count(),
        3
    );
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.many.save");
    // the files are saved; the new document asks for its name
    assert_eq!(
        (read(&a, "a.txt").as_str(), read(&a, "b.txt").as_str()),
        ("xeins", "yzwei")
    );
    assert!(asking(&e) && !e.take_out().contains(&Out::Close));
    type_text(&mut e, "c");
    key(&mut e, Key::Enter, false);
    assert_eq!(read(&a, "c.txt"), "neu");
    assert!(e.take_out().contains(&Out::Close));
}

#[test]
fn a_question_taken_back_in_the_middle_keeps_the_window_and_the_rest() {
    let a = areas("tab-stop");
    file(&a, "b.txt", "zwei");
    let mut e = editor(None, &a);
    type_text(&mut e, "neu");
    e.picked_open(chosen(&a, "b.txt"), "b.txt").unwrap();
    type_text(&mut e, "y");
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.many.save");
    assert!(asking(&e), "the name of the first one");
    key(&mut e, Key::Escape, false);
    assert!(!asking(&e) && !e.take_out().contains(&Out::Close));
    assert_eq!(read(&a, "b.txt"), "zwei", "its turn did not come");
    assert_eq!(
        e.tab_names().iter().filter(|n| n.starts_with('•')).count(),
        2
    );
    // saving the first one later does not close anything
    key(&mut e, Key::Char('s'), true);
    type_text(&mut e, "a");
    key(&mut e, Key::Enter, false);
    assert_eq!(read(&a, "a.txt"), "neu");
    assert!(!e.take_out().contains(&Out::Close));
    // "Don't save" for the one that is left: its text goes with the window
    e.close_requested().unwrap();
    assert_eq!(
        e.doc.name().as_deref(),
        Some("b.txt"),
        "it is shown with the question"
    );
    click(&mut e, "editor.ask.discard");
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(read(&a, "b.txt"), "zwei");
}

#[test]
fn the_next_start_brings_back_the_files_and_the_places_in_them() {
    let a = areas("tab-session");
    let long: String = (1..=300).map(|n| format!("Zeile {n}\n")).collect();
    file(&a, "lang.txt", &long);
    std::fs::create_dir_all(a.join("documents/tief")).unwrap();
    file(&a, "tief/b.txt", "zwei\ndrei\n");
    let mut e = start(Some("files://documents/lang.txt#line=250"), &a);
    e.show_caret().unwrap();
    // chosen in the picker: the editor has no path, and finds the file in its own places
    e.picked_open(chosen(&a, "tief/b.txt"), "b.txt").unwrap();
    assert!(e.doc.path.is_none());
    key(&mut e, Key::ArrowDown, false);
    settled(&mut e);
    click(&mut e, "editor.tab.new");
    key(&mut e, Key::PageUp, true);
    e.close_requested().unwrap();
    assert!(e.take_out().contains(&Out::Close), "nothing is unsaved");
    e.closed();
    drop(e);
    let mut e = start(None, &a);
    assert!(!asking(&e));
    assert_eq!(
        e.tab_names(),
        ["lang.txt", "b.txt"],
        "the empty one is no file"
    );
    assert_eq!(e.tabs().1, 1);
    assert_eq!(
        (e.doc.buffer.text.as_str(), e.doc.line_col()),
        ("zwei\ndrei\n", (2, 1))
    );
    // saving goes into the same file
    type_text(&mut e, "x");
    key(&mut e, Key::Char('s'), true);
    assert_eq!(read(&a, "tief/b.txt"), "zwei\nxdrei\n");
    key(&mut e, Key::Tab, true);
    assert_eq!(e.doc.line_col().0, 250);
    assert!(e.first_line() > 200, "in sight: {}", e.first_line());
    // a tab the person closes does not come back
    key(&mut e, Key::Char('w'), true);
    e.close_requested().unwrap();
    e.closed();
    drop(e);
    let mut e = start(None, &a);
    assert_eq!(e.tab_names(), ["b.txt"]);
    key(&mut e, Key::Char('w'), true);
    assert!(
        e.take_out().contains(&Out::Close),
        "the last tab closes the window"
    );
    e.closed();
    drop(e);
    assert_eq!(start(None, &a).tab_names(), ["مستند جديد"]);
}

#[test]
fn unsaved_tabs_survive_the_end_of_the_power_each_with_its_text() {
    let a = areas("tab-crash");
    file(&a, "a.txt", "eins");
    file(&a, "b.txt", "zwei");
    let mut e = start(Some("files://documents/a.txt"), &a);
    type_text(&mut e, "x");
    click(&mut e, "editor.tab.new");
    type_text(&mut e, "erste Notiz");
    click(&mut e, "editor.tab.new");
    type_text(&mut e, "zweite Notiz");
    e.picked_open(chosen(&a, "b.txt"), "b.txt").unwrap();
    settled(&mut e);
    // killed: nothing is closed in order
    drop(e);
    let mut e = start(None, &a);
    assert!(!asking(&e), "the tabs are simply there again");
    let names = ["• a.txt", "• مستند جديد", "• مستند جديد", "b.txt"];
    assert_eq!(e.tab_names(), names);
    assert_eq!(e.doc.buffer.text, "zwei");
    // dies again before the others were looked at: still nothing is lost
    e.tick(Duration::MAX);
    drop(e);
    let mut e = start(None, &a);
    assert_eq!(e.tab_names(), names);
    let mut texts = Vec::new();
    for _ in 0..4 {
        key(&mut e, Key::Tab, true);
        texts.push(e.doc.buffer.text.clone());
    }
    assert_eq!(texts, ["xeins", "erste Notiz", "zweite Notiz", "zwei"]);
    assert_eq!(read(&a, "a.txt"), "eins", "the file waits for the save");
    // giving everything up in order leaves no text behind
    e.close_requested().unwrap();
    click(&mut e, "editor.ask.discard");
    assert!(e.take_out().contains(&Out::Close));
    e.closed();
    drop(e);
    let e = start(None, &a);
    assert_eq!(e.tab_names(), ["a.txt", "b.txt"]);
    let left = std::fs::read_dir(a.join("data/recover")).unwrap().flatten();
    let copies = left.filter(|f| f.path().extension().is_some_and(|x| x == "txt"));
    assert_eq!(copies.count(), 0);
}

#[test]
fn a_file_opened_from_files_comes_to_the_tabs_of_the_last_session() {
    let a = areas("tab-uri");
    for (name, text) in [("a.txt", "eins"), ("b.txt", "zwei"), ("c.txt", "1\n2\n3\n")] {
        file(&a, name, text);
    }
    let mut e = start(Some("files://documents/a.txt"), &a);
    e.picked_open(chosen(&a, "c.txt"), "c.txt").unwrap();
    settled(&mut e);
    e.closed();
    drop(e);
    let mut e = start(Some("files://documents/b.txt"), &a);
    assert_eq!(e.tab_names(), ["a.txt", "c.txt", "b.txt"]);
    assert_eq!(e.doc.buffer.text, "zwei");
    e.tick(Duration::MAX);
    e.closed();
    drop(e);
    // a file the session has already: its tab, at the line that was asked for
    let e = start(Some("files://documents/c.txt#line=3"), &a);
    assert_eq!((e.tabs(), e.doc.line_col()), ((3, 1), (3, 1)));
}

#[test]
fn what_cannot_come_back_is_named_and_unsaved_text_comes_without_its_file() {
    let a = areas("tab-gone");
    file(&a, "a.txt", "eins");
    file(&a, "b.txt", "zwei");
    std::fs::write(a.join("fern.txt"), "drei").unwrap();
    let mut e = start(Some("files://documents/a.txt"), &a);
    type_text(&mut e, "x");
    e.picked_open(chosen(&a, "b.txt"), "b.txt").unwrap();
    settled(&mut e);
    drop(e);
    std::fs::remove_file(a.join("documents/a.txt")).unwrap();
    std::fs::remove_file(a.join("documents/b.txt")).unwrap();
    let mut e = start(None, &a);
    let said = shown(&mut e);
    assert!(said.contains("b.txt"), "{said}");
    assert_eq!(e.tab_names(), ["• a.txt"]);
    assert_eq!(e.doc.buffer.text, "xeins");
    assert!(!e.doc.has_place(), "saving asks where");
}

#[test]
fn a_second_window_has_its_own_tabs_and_takes_none_from_the_first() {
    let a = areas("tab-two");
    file(&a, "a.txt", "eins");
    file(&a, "b.txt", "zwei");
    let mut one = start(Some("files://documents/a.txt"), &a);
    type_text(&mut one, "x");
    one.tick(Duration::MAX);
    let mut two = start(Some("files://documents/b.txt"), &a);
    assert_eq!(two.tab_names(), ["b.txt"]);
    two.tick(Duration::MAX);
    // closed while the first one runs: it is gone for good
    two.closed();
    drop(two);
    // both end at once: the next start has both windows' tabs
    let mut two = start(Some("files://documents/b.txt"), &a);
    type_text(&mut two, "y");
    two.tick(Duration::MAX);
    drop((one, two));
    let mut names = start(None, &a).tab_names();
    names.sort();
    assert_eq!(names, ["• a.txt", "• b.txt"]);
}

#[test]
fn there_is_an_end_to_the_number_of_tabs_and_it_is_said() {
    let a = areas("tab-most");
    let mut e = editor(None, &a);
    for n in 0..MAX_TABS {
        type_text(&mut e, &n.to_string());
        key(&mut e, Key::Char('t'), true);
    }
    assert_eq!(e.tabs().0, MAX_TABS);
    let full = said_n(&e, "editor.tab.full", MAX_TABS);
    assert!(shown(&mut e).contains(&full), "{}", shown(&mut e));
    e.take_out();
    key(&mut e, Key::Char('o'), true);
    assert!(!e.take_out().contains(&Out::PickOpen));
}

#[test]
fn the_window_with_tabs_is_painted_in_every_language_and_on_a_phone() {
    let a = areas("tab-shot");
    file(&a, "Einkauf.txt", "Brot\nMilch\nتفاح\n");
    file(&a, "notizen.md", "# Notizen\n\n- **eins**\n- zwei\n");
    let wide = Size::new(960.0, 600.0);
    let looks = [
        ("ar", Lang::Ar, ThemeKind::Dark, wide),
        ("de", Lang::De, ThemeKind::Light, wide),
        ("en", Lang::En, ThemeKind::Dark, wide),
        (
            "ar-handy",
            Lang::Ar,
            ThemeKind::Dark,
            Size::new(360.0, 640.0),
        ),
    ];
    for (name, lang, theme, size) in looks {
        let mut e = editor_in(
            (lang, theme),
            size,
            Some("files://documents/Einkauf.txt"),
            &a,
        );
        e.picked_open(chosen(&a, "notizen.md"), "notizen.md")
            .unwrap();
        type_text(&mut e, "x");
        click(&mut e, "editor.tab.new");
        type_text(&mut e, "abc");
        key(&mut e, Key::PageUp, true);
        shot(&mut e, &format!("editor-reiter-{name}"));
        // every button of the window is inside it
        for n in e.ui.a11y_tree() {
            let r = e.ui.rect(n.id).unwrap_or_default();
            let inside = r.x >= -0.5 && r.x + r.w <= size.w + 0.5;
            assert!(inside, "{name}: {:?} at {r:?}", n.name);
        }
        e.close_requested().unwrap();
        assert!(asking(&e));
        shot(&mut e, &format!("editor-reiter-frage-{name}"));
    }
}

#[test]
fn the_question_is_answered_with_the_keyboard_alone() {
    let a = areas("tab-keys");
    let mut e = editor(None, &a);
    type_text(&mut e, "eins");
    key(&mut e, Key::Char('t'), true);
    type_text(&mut e, "zwei");
    key(&mut e, Key::Char('w'), true);
    assert!(asking(&e));
    // "Save" has the focus, "Don't save" is the one before it
    let back = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    key_with(&mut e, Key::Tab, back);
    key(&mut e, Key::Enter, false);
    assert!(!asking(&e));
    assert_eq!(
        (e.tab_names().len(), e.doc.buffer.text.as_str()),
        (1, "eins")
    );
}
