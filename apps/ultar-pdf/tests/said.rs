//! What a PDF says to the screen reader and the helper (OFFEN-PLAN 5.2a): the lines of its text
//! layer where they stand on the page.

mod common;

use common::{areas, open_and_show, pump_until, reader, DOC, WIDE};
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;

#[test]
fn the_text_of_the_visible_page_is_read() {
    let dir = areas("said", &["mixed.pdf"]);
    let mut app = reader(Some(DOC), &dir, Lang::En, ThemeKind::Dark, WIDE);
    open_and_show(&mut app);
    let texts = pump_until(&mut app, Duration::from_secs(30), |a| {
        a.doc.text(0).is_some_and(|t| !t.is_empty())
    });
    assert!(texts, "the text layer of page 1");
    app.draw().unwrap();
    let page_text = app.doc.text(0).unwrap();
    let (first, last) = page_text.runs()[0];
    let line = page_text.text(first, last);
    let tree = app.ui.a11y_tree();
    let page = tree.iter().find(|n| n.role == Role::Document).unwrap();
    let mut lines = tree.iter().filter(|n| n.id == page.id && n.part.is_some());
    let told = lines.next().unwrap();
    let name = told.name.as_ref().unwrap().resolve(app.ui.translator());
    assert_eq!(name.replace(['\u{2068}', '\u{2069}'], ""), line);
    assert!(page.rect.intersects(&told.rect) && told.rect.h > 2.0);
    let _ = std::fs::remove_dir_all(dir);
}
