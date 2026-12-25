//! What a document says to the screen reader and the helper (OFFEN-PLAN 5.2a): the visible
//! lines of the paper with their place, the line with the caret.

mod common;

use common::{app_text, areas, press, screen_pos};
use ultar_doc::App;
use ultar_ui::event::Key;
use ultar_ui::ui::Role;
use ultar_ui::Size;

#[test]
fn the_visible_lines_of_the_paper_are_read() {
    let dir = areas("said");
    let long: String = (1..=300).map(|n| format!("Absatz {n}\n")).collect();
    let mut app = app_text(&dir, &format!("Rechnung Nr. 7\n\n{long}"));
    app.draw().unwrap();
    let tree = app.ui.a11y_tree();
    let page = tree.iter().find(|n| n.role == Role::Document).unwrap();
    let said: Vec<String> = tree
        .iter()
        .filter(|n| n.id == page.id && n.part.is_some())
        .map(|n| {
            assert!(page.rect.intersects(&n.rect), "{n:?}");
            let name = n.name.as_ref().unwrap().resolve(app.ui.translator());
            name.replace(['\u{2068}', '\u{2069}'], "")
        })
        .collect();
    assert_eq!(said[..2], ["Rechnung Nr. 7", "Absatz 1"]);
    assert!(said.len() > 5 && said.len() < 200, "{}", said.len());
    let caret = tree.iter().filter(|n| n.id == page.id);
    let caret: Vec<_> = caret.filter_map(|n| app.ui.a11y_caret(n)).collect();
    assert_eq!(caret, [(0, 0)]);
    let _ = std::fs::remove_dir_all(dir);
}

/// The keyboard on the screen takes its room from the window: the line the person types in stays
/// in sight.
#[test]
fn a_lower_window_keeps_the_caret_in_sight() {
    let a = areas("lower");
    let text: Vec<String> = (0..80).map(|n| format!("paragraph {n}")).collect();
    let mut app = app_text(&a, &text.join("\n"));
    let mut size = app.ui.size();
    for _ in 0..12 {
        press(&mut app, Key::ArrowDown);
    }
    let low = |app: &mut App| {
        let at = app.doc.cursor;
        let page = app.nodes.text.unwrap();
        screen_pos(app, at).y > app.ui.rect(page).unwrap().bottom()
    };
    assert!(!low(&mut app));
    app.ui.set_size(Size::new(size.w, 420.0)).unwrap();
    app.sized(&mut size).unwrap();
    assert!(!low(&mut app), "behind the keyboard");
    let _ = std::fs::remove_dir_all(a);
}
