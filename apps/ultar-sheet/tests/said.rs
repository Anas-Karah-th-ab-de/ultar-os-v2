//! What a sheet says to the screen reader and the helper (OFFEN-PLAN 5.2a): every visible cell
//! with content by its address, and the active one.

mod common;

use common::{plain, type_text};
use ultar_i18n::Lang;
use ultar_sheet::app::SheetApp;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;

/// Address, text and "is active" of the cells told.
fn cells(app: &mut SheetApp) -> Vec<(String, String, bool)> {
    let tree = app.ui.a11y_tree();
    let grid = tree.iter().find(|n| n.role == Role::Document).unwrap().id;
    let say = |l: Option<&ultar_ui::widgets::Label>| {
        let text = l.unwrap().resolve(app.ui.translator()).into_owned();
        text.replace(['\u{2068}', '\u{2069}'], "")
    };
    tree.iter()
        .filter(|n| n.id == grid && n.role == Role::Cell)
        .map(|n| {
            let active = app.ui.a11y_caret(n).is_some();
            (say(n.description.as_ref()), say(n.name.as_ref()), active)
        })
        .collect()
}

#[test]
fn the_cells_are_read_with_their_address() {
    let dirs = common::dirs("said");
    let mut app = common::app(&dirs, Lang::En, ThemeKind::Dark, common::WIDE);
    type_text(&mut app, "Tee");
    plain(&mut app, Key::Enter);
    type_text(&mut app, "3");
    let cell = |at: &str, text: &str, active| (at.to_owned(), text.to_owned(), active);
    assert_eq!(
        cells(&mut app),
        [cell("A1", "Tee", false), cell("A2", "3", true)],
        "what is being typed too"
    );
    plain(&mut app, Key::Enter);
    let told = cells(&mut app);
    assert_eq!(
        told[2],
        cell("A3", "", true),
        "the active one also when empty"
    );
}
