//! A document another program wrote while it was open here (OFFEN-PLAN 11.1): saving asks
//! "overwrite, save a copy, or cancel" instead of overwriting silently; each answer does what
//! it says; without a change from outside nothing is asked. Through the window's own path.

mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_doc::dialogs::{Ask, Then};
use ultar_doc::state::Doc;
use ultar_doc::{App, Out};
use ultar_i18n::Lang;
use ultar_office::doc::Document;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

/// The text of a `.docx` file.
fn text_of(path: &Path) -> String {
    let doc = ultar_office::docx::read(&std::fs::read(path).unwrap()).unwrap();
    doc.to_text().trim_end().to_owned()
}

/// Another program writes `text` into `path` as a `.docx`.
fn write_from_outside(path: &Path, text: &str) {
    let bytes = ultar_office::docx::write(&Document::from_text(text)).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// A window on `documents/a.docx` ("eins") with "x" typed at its start.
fn changed_here(tag: &str) -> (PathBuf, App) {
    let areas = areas(tag);
    let file = areas.join("documents/a.docx");
    write_from_outside(&file, "eins");
    let doc = Doc::open(&file).unwrap();
    let mut app = app_with(&areas, doc, Lang::Ar, ThemeKind::Dark, (1280.0, 800.0));
    type_text(&mut app, "x");
    (areas, app)
}

#[test]
fn without_a_change_from_outside_saving_asks_nothing() {
    let (areas, mut app) = changed_here("none");
    let file = areas.join("documents/a.docx");
    let _ = std::fs::read(&file).unwrap();
    chord(&mut app, 's');
    assert!(app.ask.is_none());
    assert_eq!(text_of(&file), "xeins");
    // the app's own save is remembered: the next save asks nothing either
    type_text(&mut app, "y");
    chord(&mut app, 's');
    assert!(app.ask.is_none());
    assert!(!app.doc.dirty());
    assert_eq!(text_of(&file), "xyeins");
}

#[test]
fn overwrite_writes_over_the_changed_file() {
    let (areas, mut app) = changed_here("over");
    let file = areas.join("documents/a.docx");
    write_from_outside(&file, "von außen geschrieben");
    chord(&mut app, 's');
    assert_eq!(app.ask, Some(Ask::Outside { then: Then::Stay }));
    assert_eq!(
        text_of(&file),
        "von außen geschrieben",
        "nothing written yet"
    );
    let overwrite = app.nodes.discard.unwrap();
    click(&mut app, overwrite);
    assert!(app.ask.is_none());
    assert!(!app.doc.dirty());
    assert_eq!(text_of(&file), "xeins");
    type_text(&mut app, "z");
    chord(&mut app, 's');
    assert!(app.ask.is_none(), "the app's own version now: no question");
    assert_eq!(text_of(&file), "xzeins");
}

#[test]
fn a_copy_keeps_the_changed_file_and_the_app_goes_on_in_the_copy() {
    let (areas, mut app) = changed_here("copy");
    let file = areas.join("documents/a.docx");
    write_from_outside(&file, "von außen geschrieben");
    chord(&mut app, 's');
    assert!(matches!(app.ask, Some(Ask::Outside { .. })));
    click_ok(&mut app);
    assert!(app.ask.is_none());
    let copy = areas.join("documents/a (2).docx");
    assert_eq!(text_of(&copy), "xeins");
    assert_eq!(text_of(&file), "von außen geschrieben");
    assert_eq!(app.doc.name().as_deref(), Some("a (2).docx"));
    assert!(!app.doc.dirty());
    let uri = ultar_doc::place::uri_of(&copy, &areas);
    assert_eq!(
        app.open_uri(),
        uri.as_deref(),
        "the address follows the copy"
    );
    type_text(&mut app, "w");
    chord(&mut app, 's');
    assert!(app.ask.is_none());
    assert_eq!(text_of(&copy), "xweins");
    assert_eq!(text_of(&file), "von außen geschrieben");
}

#[test]
fn cancel_and_escape_save_nothing_and_keep_the_changes() {
    let (areas, mut app) = changed_here("cancel");
    let file = areas.join("documents/a.docx");
    write_from_outside(&file, "von außen geschrieben");
    chord(&mut app, 's');
    click_cancel(&mut app);
    assert!(app.ask.is_none());
    assert!(app.doc.dirty());
    assert_eq!(text_of(&file), "von außen geschrieben");
    assert!(!areas.join("documents/a (2).docx").exists());
    chord(&mut app, 's');
    assert!(
        matches!(app.ask, Some(Ask::Outside { .. })),
        "asked again next time"
    );
    // Escape is "cancel" too
    press(&mut app, Key::Escape);
    assert!(app.ask.is_none());
    assert!(app.doc.dirty());
    assert_eq!(text_of(&file), "von außen geschrieben");
    assert!(!areas.join("documents/a (2).docx").exists());
}

#[test]
fn closing_after_a_change_from_outside_asks_twice_and_then_closes() {
    let (areas, mut app) = changed_here("close");
    let file = areas.join("documents/a.docx");
    write_from_outside(&file, "von außen geschrieben");
    app.close_requested().unwrap();
    click_ok(&mut app);
    assert_eq!(app.ask, Some(Ask::Outside { then: Then::Close }));
    assert!(!app.take_out().contains(&Out::Close));
    click_ok(&mut app);
    assert!(app.take_out().contains(&Out::Close));
    assert_eq!(text_of(&file), "von außen geschrieben");
    assert_eq!(text_of(&areas.join("documents/a (2).docx")), "xeins");
}

#[test]
fn a_file_saved_through_the_picker_is_checked_and_its_copy_goes_through_the_picker() {
    let areas = areas("picked");
    let mut app = app(&areas);
    app.set_picker(true);
    type_text(&mut app, "mine");
    chord(&mut app, 's');
    assert!(app.take_out().iter().any(|o| matches!(o, Out::PickSave(_))));
    let made = |p: &Path| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(p)
            .unwrap()
    };
    let target = areas.join("note.docx");
    app.picked_save(made(&target), "note.docx").unwrap();
    assert_eq!(text_of(&target), "mine");
    type_text(&mut app, "!");
    write_from_outside(&target, "theirs");
    chord(&mut app, 's');
    assert!(matches!(app.ask, Some(Ask::Outside { .. })));
    click_ok(&mut app);
    assert!(app
        .take_out()
        .contains(&Out::PickSave("note (2).docx".into())));
    let second = areas.join("note (2).docx");
    app.picked_save(made(&second), "note (2).docx").unwrap();
    assert_eq!(text_of(&second), "mine!");
    assert_eq!(text_of(&target), "theirs");
    assert!(!app.doc.dirty());
}

#[test]
fn a_write_protected_file_is_not_overwritten_and_the_reason_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let (areas, mut app) = changed_here("protected");
    let file = areas.join("documents/a.docx");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o440)).unwrap();
    chord(&mut app, 's');
    let tr = app.ui.translator();
    let said = app.message.as_ref().map(|m| m.resolve(tr).into_owned());
    let why = tr.t("doc.reason.denied").into_owned();
    assert!(said.is_some_and(|s| s.contains(&why)));
    assert!(app.doc.dirty(), "nothing is lost");
    assert_eq!(text_of(&file), "eins");
}
