//! Headless renders of the dialog in Arabic and English, dark and light: they paint, the
//! layout mirrors, nothing leaves the window, every state of the folder has its surface.
//! With `ULTAR_OFFICE_PICK_SHOTS=<dir>` the pictures are written there for review.
mod common;

use common::gui::*;
use common::*;
use ultar_i18n::Lang;
use ultar_office_pick::action::Target;
use ultar_office_pick::output::EXIT_CANCELLED;
use ultar_office_pick::place::FsError;
use ultar_office_pick::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Ui;

/// A save request with two formats.
const SAVE: [&str; 7] = [
    "save",
    "--name",
    "تقرير",
    "--format",
    "Word:docx",
    "--format",
    "PDF:pdf",
];
const LANGS: [Lang; 2] = [Lang::Ar, Lang::En];

fn tag(lang: Lang) -> String {
    format!("{lang:?}").to_lowercase()
}

/// The places are at the start side (on the right in Arabic), the main button is the last
/// one at the end side, nothing is outside the window.
fn assert_layout(app: &App, ui: &Ui, tag: &str) {
    let rtl = ui.env().lang == Lang::Ar;
    let place = ui.rect(node(app, &Target::Place(0))).unwrap();
    let list = ui.rect(node(app, &Target::Items)).unwrap();
    assert_eq!(
        place.x > ui.size().w / 2.0,
        rtl,
        "{tag}: places at the start"
    );
    assert_eq!(list.x < place.x, rtl, "{tag}: the folder beside them");
    let cancel = ui.rect(node(app, &Target::Cancel)).unwrap();
    let primary = ui.rect(node(app, &Target::Primary)).unwrap();
    assert_eq!(
        primary.x < cancel.x,
        rtl,
        "{tag}: the main button at the end"
    );
    for (id, target) in &app.built().targets {
        if *target == Target::Items {
            continue; // the table scrolls
        }
        let r = ui.rect(*id).unwrap();
        let inside = r.x >= 0.0 && r.right() <= ui.size().w && r.bottom() <= ui.size().h;
        assert!(inside, "{tag}: {target:?} at {r:?}");
    }
}

#[test]
fn open_in_arabic_and_english_dark_and_light() {
    let t = sample();
    for lang in LANGS {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let tag = format!("{}-{}", tag(lang), theme.name());
            let line = ["open", "--ext", "docx,xlsx", "--multiple"];
            let (app, mut ui) = dialog(&t, lang, theme, WINDOW, &line);
            shot(&mut ui, &format!("pick-open-{tag}"));
            assert_layout(&app, &ui, &tag);
            let primary = node(&app, &Target::Primary);
            assert!(ui.is_disabled(primary), "{tag}: nothing chosen yet");
        }
    }
}

#[test]
fn save_and_the_replace_question_in_arabic_and_english_dark_and_light() {
    let t = sample();
    for lang in LANGS {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let tag = format!("{}-{}", tag(lang), theme.name());
            let (mut app, mut ui) = dialog(&t, lang, theme, WINDOW, &SAVE);
            shot(&mut ui, &format!("pick-save-{tag}"));
            assert_layout(&app, &ui, &tag);
            let name = ui.rect(node(&app, &Target::Name)).unwrap();
            let format = ui.rect(node(&app, &Target::Format)).unwrap();
            let rtl = lang == Lang::Ar;
            assert_eq!(format.x < name.x, rtl, "{tag}: the format after the name");
            let primary = node(&app, &Target::Primary);
            click(&mut app, &mut ui, primary);
            assert!(app.built().dialog.is_some(), "{tag}: the file is there");
            shot(&mut ui, &format!("pick-replace-{tag}"));
        }
    }
}

#[test]
fn an_empty_folder_and_one_without_files_of_the_kind_asked_for() {
    let t = sample();
    for lang in LANGS {
        let start = t.path("documents/مشاريع");
        let (app, mut ui) = open(&t, lang, &["open", "--start", start.to_str().unwrap()]);
        assert!(app.built().items.is_none());
        assert!(app.state.shown.entries.is_empty() && app.state.shown.filtered == 0);
        shot(&mut ui, &format!("pick-empty-{}", tag(lang)));
        let start = t.path("documents/عقود");
        let line = ["open", "--ext", "pptx", "--start", start.to_str().unwrap()];
        let (app, mut ui) = open(&t, lang, &line);
        assert_eq!(app.state.shown.filtered, 1);
        assert!(app.built().items.is_none());
        shot(&mut ui, &format!("pick-filtered-{}", tag(lang)));
    }
}

#[test]
fn a_folder_with_more_entries_than_are_read_says_so() {
    let t = sample();
    t.dir("downloads/big");
    for i in 0..5003 {
        std::fs::write(t.path(&format!("downloads/big/f{i:04}.docx")), b"").unwrap();
    }
    let big = t.path("downloads/big");
    for lang in LANGS {
        let (app, mut ui) = open(&t, lang, &["open", "--start", big.to_str().unwrap()]);
        assert!(app.state.shown.truncated);
        assert_eq!(app.built().rows.len(), 5000);
        assert!(ui.node_count() < 100, "the rows are no nodes");
        shot(&mut ui, &format!("pick-truncated-{}", tag(lang)));
    }
}

#[test]
fn a_folder_that_cannot_be_read_says_what_to_do_and_can_be_tried_again() {
    for lang in LANGS {
        let t = sample();
        let start = t.path("documents/مشاريع");
        let (mut app, mut ui) = open(&t, lang, &["open", "--start", start.to_str().unwrap()]);
        std::fs::remove_dir(&start).unwrap();
        plain(&mut app, &mut ui, Key::F(5));
        assert_eq!(app.state.shown.error, Some(FsError::Gone));
        assert!(ui.is_disabled(node(&app, &Target::Primary)));
        shot(&mut ui, &format!("pick-error-{}", tag(lang)));
        std::fs::create_dir(&start).unwrap();
        let retry = node(&app, &Target::Retry);
        click(&mut app, &mut ui, retry);
        assert_eq!(app.state.shown.error, None);
        assert!(app.built().node(&Target::Retry).is_none());
    }
}

#[test]
fn without_a_granted_area_the_dialog_says_so_and_can_only_be_cancelled() {
    let bare = Tmp::bare();
    for lang in LANGS {
        let (mut app, mut ui) = open(&bare, lang, &["save", "--name", "a.docx"]);
        assert!(app.state.folder.is_none());
        assert!(app.built().node(&Target::Place(0)).is_none());
        assert!(app.built().name.is_none(), "nowhere to save: no name field");
        assert!(ui.is_disabled(node(&app, &Target::Primary)));
        shot(&mut ui, &format!("pick-none-{}", tag(lang)));
        let cancel = node(&app, &Target::Cancel);
        click(&mut app, &mut ui, cancel);
        assert_eq!(app.answer().unwrap().unwrap().code, EXIT_CANCELLED);
    }
}

#[test]
fn a_narrow_window_has_the_places_as_one_select() {
    let t = sample();
    for lang in LANGS {
        let (mut app, mut ui) = dialog(&t, lang, ThemeKind::Dark, PHONE, &SAVE);
        assert!(app.built().node(&Target::Place(0)).is_none());
        for target in [
            Target::Places,
            Target::Name,
            Target::Format,
            Target::Primary,
        ] {
            let r = ui.rect(node(&app, &target)).unwrap();
            let inside = r.x >= 0.0 && r.right() <= PHONE.w && r.bottom() <= PHONE.h;
            assert!(inside, "{lang:?}: {target:?} at {r:?}");
        }
        shot(&mut ui, &format!("pick-compact-{}", tag(lang)));
        // the window grows: the places come back as a list, the name typed so far stays
        type_text(&mut app, &mut ui, "x");
        ui.set_size(WINDOW).unwrap();
        app.resized(&mut ui).unwrap();
        ui.layout();
        assert!(app.built().node(&Target::Places).is_none());
        assert_layout(&app, &ui, &tag(lang));
        assert_eq!(ui.text(app.built().name.unwrap()).unwrap(), "تقريرx");
    }
}

#[test]
fn every_operable_node_has_a_name() {
    let t = sample();
    for line in [&["open"][..], &SAVE[..]] {
        let (mut app, mut ui) = open(&t, Lang::Ar, line);
        if line[0] == "save" {
            let primary = node(&app, &Target::Primary);
            click(&mut app, &mut ui, primary);
            assert!(app.built().dialog.is_some());
        }
        for n in ui.a11y_tree() {
            if n.focusable {
                assert!(n.name.is_some(), "{:?} has no accessible name", n.role);
            }
        }
    }
}
