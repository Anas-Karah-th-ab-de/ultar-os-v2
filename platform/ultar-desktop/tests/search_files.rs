//! The files source of the search (`search.source.files`, DESKTOP-SPEC §5.1 "Suche"), reached
//! the way a person does: typing into the field of the start surface and the overview. The
//! names come from a real walk through areas on disk (`model::file_search::walk`); a hit says
//! where it lies, a click opens it with its default app (the launcher resolves its URI) and
//! remembers it; the switch of Settings takes the hits away.

mod common;

use common::*;
use ultar_desktop::app::desktop::link::apply_setting;
use ultar_desktop::model::file_search::{walk, Budget, FileIndex, FoundFile};
use ultar_desktop::model::search::Hit;
use ultar_desktop::model::{Open, StartView};
use ultar_desktop::shell::Effect;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

/// Areas on disk with a few files, walked as the shell walks them.
fn walked(tag: &str) -> FileIndex {
    let root = std::env::temp_dir().join(format!("desk-sf-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["documents/Projekte", "downloads", "trash"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    for file in [
        "documents/Bericht 2026.pdf",
        "documents/Projekte/Bericht Lager.xlsx",
        "documents/Projekte/عقد الإيجار.docx",
        "downloads/notes.txt",
        "trash/Bericht alt.pdf",
    ] {
        std::fs::write(root.join(file), b"x").unwrap();
    }
    let index = walk(&root, &[], Budget::default());
    let _ = std::fs::remove_dir_all(&root);
    index
}

fn found(index: &FileIndex, name: &str) -> FoundFile {
    let file = index.files.iter().find(|f| f.name == name);
    file.unwrap_or_else(|| panic!("{name} was not walked"))
        .clone()
}

fn searching(lang: Lang, index: &FileIndex, text: &str) -> Harness {
    let mut h = Harness::new(lang, ThemeKind::Dark);
    h.shell.d.overview.files = index.clone();
    h.click_bar(Target::Search);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    h.type_popup(text);
    h
}

/// What a screen reader says on the open popup contains `text`.
fn says(h: &mut Harness, text: &str) -> bool {
    let tr = h.shell.tr.clone();
    let p = h.popup.as_mut().expect("a popup is open");
    let tree = p.view.ui.a11y_tree();
    tree.iter().any(|n| n.describe(&tr).contains(text))
}

#[test]
fn a_file_is_found_by_its_name_and_says_where_it_lies() {
    let index = walked("found");
    let report = Target::Result(Hit::File(found(&index, "Bericht 2026.pdf")));
    let stock = Target::Result(Hit::File(found(&index, "Bericht Lager.xlsx")));
    let mut h = searching(Lang::En, &index, "bericht");
    assert!(h.popup_target(&report), "the file directly in Documents");
    assert!(h.popup_target(&stock), "the file in a folder of Documents");
    assert!(says(&mut h, "Documents › Projekte"), "where it lies");
    let group = h.shell.tr.t("desk.ov.group.files").into_owned();
    assert!(says(&mut h, &group));
    // Nothing of the trash, and nothing that does not match.
    let names: Vec<&str> = index.files.iter().map(|f| f.name.as_str()).collect();
    assert!(!names.contains(&"Bericht alt.pdf"));
    assert!(!h.popup_target(&Target::Result(Hit::File(found(&index, "notes.txt")))));
    // An Arabic name, without regard to the hamza.
    let contract = Target::Result(Hit::File(found(&index, "عقد الإيجار.docx")));
    let mut h = searching(Lang::Ar, &index, "الايجار");
    assert!(h.popup_target(&contract));
    assert!(says(&mut h, "المستندات › Projekte"));
}

#[test]
fn a_click_on_a_file_opens_it_with_its_app_and_remembers_it() {
    let index = walked("open");
    let file = found(&index, "Bericht 2026.pdf");
    let mut h = searching(Lang::En, &index, "2026");
    h.click_popup(Target::Result(Hit::File(file)));
    assert_eq!(
        h.take(),
        vec![
            Effect::OpenFile {
                uri: "files://documents/Bericht%202026.pdf".into(),
                name: "Bericht 2026.pdf".into(),
            },
            Effect::History,
        ]
    );
    assert_eq!(h.shell.d.open, Open::None);
    // Enter in the overview opens the first result the same way.
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.overview.files = index.clone();
    let out = h.shell.on_shell_key(15); // Super+Tab: the overview with the caret in its field
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Overview);
    h.type_popup("Lager");
    h.key_popup(ultar_ui::event::Key::Enter);
    let uri = "files://documents/Projekte/Bericht%20Lager.xlsx";
    assert!(h.take().iter().any(|e| matches!(
        e,
        Effect::OpenFile { uri: u, .. } if u == uri
    )));
}

#[test]
fn the_switch_of_settings_takes_the_files_away() {
    let index = walked("switch");
    let report = Target::Result(Hit::File(found(&index, "Bericht 2026.pdf")));
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.overview.files = index.clone();
    let off = ultar_bus::messages::settings::SettingValue::Flag(false);
    apply_setting(&mut h.shell.d, "search.source.files", &off);
    assert!(!h.shell.d.overview.sources.files);
    h.click_bar(Target::Search);
    h.type_popup("bericht");
    assert!(!h.popup_target(&report), "switched off: no file");
    let on = ultar_bus::messages::settings::SettingValue::Flag(true);
    apply_setting(&mut h.shell.d, "search.source.files", &on);
    h.type_popup(" ");
    assert!(h.popup_target(&report), "on again: found again");
}

/// `search.file_places`: other places forget the names, so that the next turn walks the new ones
/// (`app/desktop/file_scan.rs`); any other value of the setting changes nothing.
#[test]
fn the_places_of_settings_reach_the_search() {
    use ultar_bus::messages::settings::SettingValue;
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    h.shell.d.overview.files = walked("places");
    let places = vec!["/data/ultar/areas/documents/Projekte".to_owned()];
    let list = SettingValue::List(places.clone());
    apply_setting(
        &mut h.shell.d,
        "search.file_places",
        &SettingValue::Flag(true),
    );
    assert!(!h.shell.d.overview.files.files.is_empty());
    apply_setting(&mut h.shell.d, "search.file_places", &list);
    assert_eq!(h.shell.d.overview.places, places);
    assert!(h.shell.d.overview.files.files.is_empty());
    assert!(ultar_desktop::app::desktop::link::FOLLOWED.contains(&"search.file_places"));
}
