//! A document whose name holds what nobody sees: a mark of direction, a blank without a width, a
//! control character. The window shows them wherever the name stands – in its title, in a question
//! and in what it says after a save –, and an Arabic name stays as it is.

mod common;

use common::*;
use ultar_doc::state::Doc;
use ultar_doc::App;
use ultar_i18n::Lang;
use ultar_office::doc::Document;
use ultar_ui::tokens::ThemeKind;

#[test]
fn a_file_name_hides_nothing() {
    let strange = "Brief\u{202E}fdp\u{200B}\u{7}.docx";
    let seen = "Brief\u{FFFD}fdp\u{FFFD}\u{FFFD}.docx";
    let plain = "رسالة أنس.docx";
    for (tag, name, seen) in [("strange", strange, seen), ("plain", plain, plain)] {
        let areas = areas(tag);
        let file = areas.join("documents").join(name);
        let written = |text: &str| ultar_office::docx::write(&Document::from_text(text)).unwrap();
        std::fs::write(&file, written("eins")).unwrap();
        let doc = Doc::open(&file).unwrap();
        let mut app = app_with(&areas, doc, Lang::Ar, ThemeKind::Dark, (1280.0, 800.0));
        let named = |app: &mut App, place: &str| {
            let tree = app.ui.a11y_tree();
            let said = tree.iter().map(|n| n.describe(app.ui.translator()));
            let text = said.collect::<Vec<_>>().join("\n");
            for text in [text, app.title()] {
                let hidden = text.find(['\u{202E}', '\u{200B}', '\u{7}']);
                assert!(hidden.is_none() && text.contains(seen), "{place}: {text:?}");
            }
        };
        type_text(&mut app, "x");
        std::fs::write(&file, written("von außen")).unwrap();
        chord(&mut app, 's');
        assert!(app.ask.is_some());
        named(&mut app, "question");
        let overwrite = app.nodes.discard.unwrap();
        click(&mut app, overwrite);
        assert!(app.ask.is_none() && !app.doc.dirty());
        named(&mut app, "saved");
    }
}
