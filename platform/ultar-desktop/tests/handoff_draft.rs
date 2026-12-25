//! "Continue from …?" when what travels is not saved on the other device (OFFEN-PLAN 6.4): the
//! question calls it a draft, in every language, and says nothing of it otherwise.

mod common;

use common::shots::{blank_of, check, over, VARIANTS};
use ultar_bus::messages::mesh::{DeviceKind, Stage};
use ultar_bus::messages::mesh_dialog::AskHandoff;
use ultar_desktop::dialog::{self, Dialogs, Question};
use ultar_desktop::view::{Look, View};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

fn letter(draft: bool, lang: Lang, theme: ThemeKind) -> View {
    letter_from("KM One", draft, lang, theme)
}

fn letter_from(name: &str, draft: bool, lang: Lang, theme: ThemeKind) -> View {
    let mut d = Dialogs::default();
    let question = AskHandoff {
        from_name: name.into(),
        from_kind: DeviceKind::Phone,
        title: "Mietvertrag.docx".into(),
        app: "doc".into(),
        size: Some(49_152),
        stage: Stage::State,
        draft,
    };
    d.ask(1, Question::Handoff(question), 0);
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let look = Look::new(lang, theme);
    dialog::view::build(&d, 0, look, &tr).unwrap().unwrap()
}

#[test]
fn a_draft_is_called_one_and_a_saved_file_is_not() {
    let words = [
        (Lang::Ar, "مسودة"),
        (Lang::En, "Draft"),
        (Lang::De, "Entwurf"),
    ];
    for (lang, word) in words {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        for draft in [true, false] {
            let mut v = letter(draft, lang, ThemeKind::Dark);
            let names = v.ui.a11y_tree().into_iter().filter_map(|n| n.name);
            let said: Vec<String> = names
                .map(|name: Label| name.resolve(&tr).into_owned())
                .filter(|text| text.contains(word))
                .collect();
            assert_eq!(said.len(), usize::from(draft), "{lang:?}: {said:?}");
            assert!(said.iter().all(|text| text.contains("KM One")), "{said:?}");
        }
    }
}

/// Whatever the other device is called, the line can be read to its end: it goes on below (two
/// installed devices, 2026-12-25: "… sind auf arbeitsplatz noch nicht ges").
#[test]
fn a_long_line_about_a_draft_goes_on_below() {
    let height = |name: &str, lang: Lang, word: &str| {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let mut v = letter_from(name, true, lang, ThemeKind::Dark);
        let mut parts = v.ui.a11y_tree().into_iter();
        let says = |n: &ultar_ui::ui::A11yNode| {
            let name = n.name.as_ref().map(|name| name.resolve(&tr).into_owned());
            name.is_some_and(|text| text.contains(word))
        };
        parts.find(says).unwrap().rect.h
    };
    let line = height("PC", Lang::En, "Draft");
    for name in ["arbeitsplatz", "der-rechner-oben"] {
        assert_eq!(height(name, Lang::De, "Entwurf"), 2.0 * line, "{name}");
    }
}

#[test]
fn the_question_about_a_draft_looks_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut v = letter(true, lang, theme);
        let size = v.ui.size();
        let mut img = blank_of(theme, size);
        over(&mut img, &mut v, size, (0, 0));
        check("dialog-handoff-draft", lang, theme, &img, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
