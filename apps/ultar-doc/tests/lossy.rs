//! What a save would lose has a name in every language, and the notice with the longest list a
//! file can bring still shows its button in the smallest windows (OFFEN-PLAN 9.14).

mod common;

use common::*;
use ultar_doc::dialogs::Ask;
use ultar_doc::state::Doc;
use ultar_i18n::Lang;
use ultar_office::docx::FEATURES;
use ultar_ui::tokens::ThemeKind;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::En, Lang::De];

#[test]
fn every_part_that_is_lost_has_a_name() {
    for lang in LANGS {
        let texts = ultar_doc::i18n::translator(lang);
        for key in FEATURES {
            let key = format!("doc.lossy.{key}");
            let own = texts.lookup(&key).is_some_and(|(found, _)| found == lang);
            assert!(own, "{lang:?} {key}");
        }
    }
}

#[test]
fn the_longest_notice_can_be_answered_in_every_window() {
    let dir = areas("all-lost");
    for lang in LANGS {
        for size in [(360.0, 720.0), (720.0, 360.0), (900.0, 600.0)] {
            let mut doc = Doc::new();
            doc.lossy = FEATURES.to_vec();
            let mut app = app_with(&dir, doc, lang, ThemeKind::Dark, size);
            assert_eq!(app.ask, Some(Ask::Lossy));
            app.ui.layout();
            let ok = app.nodes.ok.expect("the button");
            let at = app.ui.rect(ok).expect("it is laid out");
            let inside = at.y >= 0.0 && at.y + at.h <= size.1;
            assert!(inside, "{lang:?} {size:?} {at:?}");
            click(&mut app, ok);
            assert_eq!(app.ask, None, "{lang:?} {size:?}");
        }
    }
}
