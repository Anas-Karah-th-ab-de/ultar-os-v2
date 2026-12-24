//! What a document says to the screen reader and the helper (OFFEN-PLAN 5.2a): the visible
//! lines of the paper with their place, the line with the caret.

mod common;

use common::{app_text, areas};
use ultar_ui::ui::Role;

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
