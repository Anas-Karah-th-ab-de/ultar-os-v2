//! What the editor's text says to the screen reader and the helper (OFFEN-PLAN 5.2a): the
//! visible lines of the picture, the caret and the selection.

mod common;

use common::{areas, editor, key};
use ultar_editor::app::Editor;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::ui::{A11yNode, Role, Ui};
use ultar_ui::Size;

fn plain(ui: &Ui, node: &A11yNode) -> String {
    let name = node.name.as_ref().unwrap().resolve(ui.translator());
    name.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn the_visible_lines_are_read_and_the_caret_is_known() {
    let dir = areas("said");
    let text: String = (1..=200).map(|n| format!("سطر {n}\n")).collect();
    std::fs::write(dir.join("documents/a.txt"), format!("Hallo Welt\n\n{text}")).unwrap();
    let mut e = editor(Some("files://documents/a.txt"), &dir);
    let tree = e.ui.a11y_tree();
    let page = tree.iter().find(|n| n.role == Role::Document).unwrap();
    let lines: Vec<&A11yNode> = tree
        .iter()
        .filter(|n| n.id == page.id && n.part.is_some())
        .collect();
    assert_eq!(plain(&e.ui, lines[0]), "Hallo Welt");
    assert_eq!(
        plain(&e.ui, lines[1]),
        "سطر 1",
        "the blank line is left out"
    );
    assert!(lines.len() > 5 && lines.len() < 100, "only what is shown");
    assert!(lines.iter().all(|n| page.rect.intersects(&n.rect)));
    assert_eq!(e.ui.a11y_caret(lines[0]), Some((0, 0)));
    // three characters selected, then the caret in the blank line
    for _ in 0..3 {
        let modifiers = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let key = Key::ArrowRight;
        e.key(Event::Key { key, modifiers }).unwrap();
    }
    let tree = e.ui.a11y_tree();
    let first = tree.iter().find(|n| n.id == page.id && n.part == Some(0));
    assert_eq!(e.ui.a11y_caret(first.unwrap()), Some((0, 3)));
    key(&mut e, Key::ArrowDown, false);
    let tree = e.ui.a11y_tree();
    let blank = tree.iter().find(|n| n.id == page.id && n.part == Some(1));
    let blank = blank.unwrap();
    assert_eq!(
        (plain(&e.ui, blank), blank.state.focused),
        (String::new(), true)
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// The keyboard on the screen takes its room from the window: the line the person types in stays
/// in sight. A window that is made lower while they read elsewhere does not jump back to it.
#[test]
fn a_lower_window_keeps_the_line_typed_in_in_sight() {
    let dir = areas("lower");
    let text: String = (1..=200).map(|n| format!("line {n}\n")).collect();
    std::fs::write(dir.join("documents/a.txt"), text).unwrap();
    let mut e = editor(Some("files://documents/a.txt"), &dir);
    let typed_in = |e: &mut Editor| {
        let tree = e.ui.a11y_tree();
        tree.iter().any(|n| n.part.is_some() && n.state.focused)
    };
    let mut size = e.ui.size();
    for _ in 0..15 {
        key(&mut e, Key::ArrowDown, false);
    }
    assert!(typed_in(&mut e));
    e.ui.set_size(Size::new(size.w, 300.0)).unwrap();
    e.sized(&mut size).unwrap();
    assert!(typed_in(&mut e), "behind the keyboard");
    // read on far below, then the window gets lower: it stays there
    e.ui.set_size(Size::new(size.w, 560.0)).unwrap();
    e.sized(&mut size).unwrap();
    let page = e.ui.a11y_tree();
    let page = page.iter().find(|n| n.role == Role::Document).unwrap();
    let pos = page.rect.center();
    let wheel = Event::Scroll { pos, lines: 60.0 };
    e.pointer(wheel).unwrap();
    assert!(!typed_in(&mut e));
    e.ui.set_size(Size::new(size.w, 300.0)).unwrap();
    e.sized(&mut size).unwrap();
    assert!(!typed_in(&mut e), "pulled away from what is read");
    let _ = std::fs::remove_dir_all(dir);
}
