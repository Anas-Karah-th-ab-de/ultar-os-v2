//! The document app with a system picker (`docs/integration/file-picker.md`): "save as",
//! "export as PDF" and "insert picture" ask the person in the Files window and work on
//! the open file that is handed over – the app has no path to it and writes nothing into
//! its own areas. The test plays the window: it answers with the files the launcher
//! would hand over.

mod common;

use common::*;
use std::fs::File;
use std::path::Path;
use ultar_doc::commands::Cmd;
use ultar_doc::state::Doc;
use ultar_doc::Out;
use ultar_ui::event::Key;

/// The new file the launcher makes for "save as": it did not exist, write-only.
fn made(path: &Path) -> File {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap()
}

fn asked_to_save(app: &mut ultar_doc::App, ending: &str) -> bool {
    let out = app.take_out();
    out.iter()
        .any(|o| matches!(o, Out::PickSave(name) if name.ends_with(ending)))
}

fn saved_text(path: &Path) -> String {
    let doc = Doc::open(path).unwrap();
    doc.item_text(0, None).unwrap()
}

#[test]
fn save_as_goes_into_the_file_handed_over_and_later_saves_into_it_again() {
    let a = areas("pick-save");
    let chosen = a.join("chosen");
    std::fs::create_dir_all(&chosen).unwrap();
    let mut app = app_text(&a, "hello");
    app.set_picker(true);
    // "save as" asks the window, not for a name
    press_cmd(&mut app, Cmd::SaveAs);
    assert!(app.ask.is_none(), "no name question");
    assert!(asked_to_save(&mut app, ".docx"));
    let target = chosen.join("made.docx");
    app.picked_save(made(&target), "made.docx").unwrap();
    assert!(!app.doc.dirty());
    assert_eq!(app.doc.name().as_deref(), Some("made.docx"));
    assert!(app.doc.path.is_none(), "the app has no path to it");
    assert_eq!(saved_text(&target), "hello");
    // a later Ctrl+S goes into the same file, without a question
    type_text(&mut app, "x");
    assert!(app.doc.dirty());
    key(&mut app, Key::Char('s'), ctrl());
    assert!(app.ask.is_none() && !app.doc.dirty());
    assert_eq!(saved_text(&target), "xhello");
    assert!(app
        .take_out()
        .iter()
        .all(|o| !matches!(o, Out::PickSave(_))));
    // nothing was written into the app's own areas
    let own: Vec<_> = std::fs::read_dir(a.join("documents"))
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert!(own.is_empty(), "{own:?}");
    // a name that is no .docx is refused: the document keeps its file
    press_cmd(&mut app, Cmd::SaveAs);
    assert!(asked_to_save(&mut app, "made.docx"), "suggests its name");
    let wrong = chosen.join("notes.txt");
    app.picked_save(made(&wrong), "notes.txt").unwrap();
    assert_eq!(app.doc.name().as_deref(), Some("made.docx"));
    assert!(app.message.is_some());
    assert_eq!(std::fs::read(&wrong).unwrap(), b"");
    // an answer nobody asked for changes nothing
    let stray = chosen.join("stray.docx");
    app.picked_save(made(&stray), "stray.docx").unwrap();
    assert_eq!(app.doc.name().as_deref(), Some("made.docx"));
    assert_eq!(std::fs::read(&stray).unwrap(), b"");
}

#[test]
fn a_new_document_is_saved_through_the_picker_and_the_window_closes_after_it() {
    let a = areas("pick-close");
    let mut app = app(&a);
    app.set_picker(true);
    type_text(&mut app, "note");
    app.close_requested().unwrap();
    assert!(!app.take_out().contains(&Out::Close), "asks first");
    click_ok(&mut app);
    assert!(app.ask.is_none());
    assert!(asked_to_save(&mut app, ".docx"));
    let target = a.join("note.docx");
    app.picked_save(made(&target), "note.docx").unwrap();
    assert_eq!(saved_text(&target), "note");
    assert!(app.take_out().contains(&Out::Close));
}

#[test]
fn the_pdf_is_written_into_and_a_picture_read_from_the_file_handed_over() {
    let a = areas("pick-more");
    let mut app = app_text(&a, "hello");
    app.set_picker(true);
    press_cmd(&mut app, Cmd::Pdf);
    assert!(app.ask.is_none());
    assert!(asked_to_save(&mut app, ".pdf"));
    let pdf = a.join("out.pdf");
    app.picked_save(made(&pdf), "out.pdf").unwrap();
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    assert_eq!(app.doc.name(), None, "the document itself was not saved");
    // a picture: the chosen file arrives open for reading
    press_cmd(&mut app, Cmd::Picture);
    assert!(app.ask.is_none());
    assert!(app.take_out().contains(&Out::PickOpen));
    let png = a.join("p.png");
    sample_png(&png);
    app.picked_open(&mut File::open(&png).unwrap(), "p.png")
        .unwrap();
    assert_eq!(first_picture(&app).bytes, std::fs::read(&png).unwrap());
    // what is no picture is said and not inserted
    press_cmd(&mut app, Cmd::Picture);
    app.take_out();
    let before = app.doc.document.blocks.len();
    app.picked_open(&mut File::open(&pdf).unwrap(), "out.pdf")
        .unwrap();
    assert_eq!(app.doc.document.blocks.len(), before);
    // the picker could not hand anything over: said, nothing waits any more
    press_cmd(&mut app, Cmd::Pdf);
    app.pick_failed().unwrap();
    assert!(app.message.is_some());
    let late = a.join("late.pdf");
    app.picked_save(made(&late), "late.pdf").unwrap();
    assert_eq!(std::fs::read(&late).unwrap(), b"");
}

#[test]
fn without_a_picker_the_name_question_stays() {
    let a = areas("pick-none");
    let mut app = app_text(&a, "hello");
    press_cmd(&mut app, Cmd::SaveAs);
    assert!(app.ask.is_some());
    assert!(app
        .take_out()
        .iter()
        .all(|o| !matches!(o, Out::PickSave(_))));
}
