//! The shell's own tools in the search of the start surface (DESKTOP-SPEC §5.1 "Suche"), each
//! reached the way a person does – typing into the field and clicking the result: a character
//! goes into the field, a command runs, a calculation is shown, an app from the Store's
//! catalogue that is not installed opens the Store on it.

mod common;

use common::*;
use ultar_desktop::model::search::{Command, Hit};
use ultar_desktop::model::{Open, StartView};
use ultar_desktop::shell::{Effect, Opening};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn searching(lang: Lang, text: &str) -> Harness {
    let mut h = Harness::new(lang, ThemeKind::Dark);
    h.click_bar(Target::Search);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    h.type_popup(text);
    h
}

#[test]
fn a_character_found_by_its_name_goes_into_the_field() {
    for (lang, name) in [(Lang::En, "red heart"), (Lang::Ar, "قلب أحمر")] {
        let mut h = searching(lang, name);
        let hit = Target::Result(Hit::Character("❤".into()));
        assert!(h.popup_target(&hit), "{lang:?}: no character for {name}");
        h.click_popup(hit);
        assert!(h.take().is_empty());
        assert_eq!(h.shell.d.overview.query, format!("{name}❤"));
        assert_eq!(h.popup_text(&Target::SearchField), format!("{name}❤"));
    }
}

#[test]
fn the_commands_of_the_search_run() {
    let mut h = searching(Lang::En, "lock");
    h.click_popup(Target::Result(Hit::Command(Command::Lock)));
    assert_eq!(h.take(), vec![Effect::Lock]);
    assert_eq!(h.shell.d.open, Open::None);
    let mut h = searching(Lang::En, "power");
    h.click_popup(Target::Result(Hit::Command(Command::Power)));
    assert_eq!(h.shell.d.open, Open::PowerMenu);
    let mut h = searching(Lang::En, "quick settings");
    h.click_popup(Target::Result(Hit::Command(Command::QuickSettings)));
    assert!(matches!(h.shell.d.open, Open::Quick(_)));
}

#[test]
fn a_calculation_is_shown_in_both_number_forms() {
    let h = searching(Lang::En, "12*3+0.5");
    assert!(h.popup_target(&Target::Result(Hit::Calc("36.5".into()))));
    // Arabic-Indic digits, × and the Arabic decimal comma
    let mut h = searching(Lang::Ar, "١٢×٣+٠٫٥");
    assert!(h.popup_target(&Target::Result(Hit::Calc("36.5".into()))));
    // choosing it changes nothing: copying needs a clipboard the shell does not have yet
    h.click_popup(Target::Result(Hit::Calc("36.5".into())));
    assert!(h.take().is_empty());
}

#[test]
fn an_app_of_the_stores_catalogue_opens_the_store_on_it() {
    use ultar_catalog::{CatalogApp, Loc, PackagePin, Source};
    let loc = |ar: &str, en: &str| Loc {
        ar: ar.into(),
        en: en.into(),
        de: None,
    };
    let office = CatalogApp {
        id: "km-office".into(),
        name: loc("مكتب", "Office suite"),
        summary: loc("s", "s"),
        description: loc("d", "d"),
        publisher: "p".into(),
        category: "office".into(),
        icon: "office".into(),
        source: Source::Ultar,
        version: Some("1.0.0".into()),
        size_download: None,
        size_installed: None,
        file_types: Vec::new(),
        permissions: Vec::new(),
        requires: Vec::new(),
        pin: PackagePin::default(),
    };
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.overview.store = Some(ultar_catalog::Catalog {
        format_version: ultar_catalog::FORMAT_VERSION,
        generated: None,
        news: None,
        components: Vec::new(),
        apps: vec![office],
    });
    h.click_bar(Target::Search);
    h.type_popup("office suite");
    let hit = Target::Result(Hit::Store("km-office".into()));
    assert!(h.popup_target(&hit));
    h.click_popup(hit);
    assert_eq!(
        h.take(),
        vec![Effect::Launch {
            app: "org.ultar.store".into(),
            open: Opening::store_page("km-office", false),
        }]
    );
}
