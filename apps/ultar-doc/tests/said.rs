//! What a document says to the screen reader and the helper (OFFEN-PLAN 5.2a): the visible
//! lines of the paper with their place, the line with the caret; and how many words it has.

mod common;

use common::{app_text, app_with, areas};
use ultar_doc::state::Doc;
use ultar_i18n::Lang;
use ultar_office::doc::Document;
use ultar_ui::tokens::ThemeKind;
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

/// "1 Wörter" and "2 كلمة" stood in the line below: the number of words has the form the language
/// wants for it.
#[test]
fn the_line_below_counts_words_in_the_form_of_the_language() {
    let dir = areas("words");
    for (lang, text, wanted) in [
        (Lang::De, "Haus", "Ein Wort"),
        (Lang::De, "Haus am See", "3 Wörter"),
        (Lang::En, "House", "One word"),
        (Lang::En, "", "0 words"),
        (Lang::Ar, "بيت كبير", "كلمتان"),
        (Lang::Ar, "بيت كبير جدا", "3 كلمات"),
    ] {
        let doc = Doc::from_document(Document::from_text(text));
        let mut app = app_with(&dir, doc, lang, ThemeKind::Dark, (1280.0, 800.0));
        let tr = ultar_doc::i18n::translator(lang);
        let names = app.ui.a11y_tree().into_iter().filter_map(|n| n.name);
        let said: Vec<String> = names
            .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
        let line = said.iter().find(|t| t.contains(wanted));
        assert!(line.is_some(), "{lang:?} {text:?}: {said:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
