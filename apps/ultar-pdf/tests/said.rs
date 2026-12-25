//! What a PDF says to the screen reader and the helper (OFFEN-PLAN 5.2a): the lines of its text
//! layer where they stand on the page. And what the window says when the helper did something.

mod common;

use common::{areas, open_and_show, pump_until, reader, DOC, WIDE};
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;
use ultar_ui::widgets::{Label, Toast, Tone};
use ultar_ui::{audit, snapshot};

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

/// A toast has one line and shortens what does not fit: none of these texts may need that.
#[test]
fn what_the_helper_did_is_read_whole() {
    let mut wrong = Vec::new();
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for size in [WIDE, (360.0, 640.0)] {
            for done in ["open", "go_to_page", "search", "copy_text"] {
                let mut ui = common::ui(lang, ThemeKind::Dark, size);
                let key = format!("pdf.agent.{done}");
                let toast = Toast::new(1, Tone::Info, Label::key(key));
                ui.show_toast(toast).unwrap();
                let (_, seen) = audit::record(|| snapshot::render(&mut ui).unwrap());
                assert!(!seen.texts.is_empty(), "{done} is not drawn");
                let cut = seen.texts.into_iter().filter(|t| t.truncated);
                wrong.extend(cut.map(|t| format!("{lang:?} {}: {}", size.0, t.text)));
            }
        }
    }
    assert!(wrong.is_empty(), "shortened:\n{}", wrong.join("\n"));
}
