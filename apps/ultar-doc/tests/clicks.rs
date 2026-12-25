//! Every button of the tool bar, clicked through the widget tree, has its effect (no dead
//! click); "New" with unsaved changes goes on to the new document after saving; a damaged
//! `.docx` is called damaged.

mod common;

use common::*;
use std::sync::Arc;
use ultar_bus::messages::print::{AddOutcome, PrintJob, PrintOutcome, Printer};
use ultar_doc::commands::{shown, Class, Cmd};
use ultar_doc::dialogs::Ask;
use ultar_doc::App;
use ultar_printing::{Feed, PrintPort};

/// Everything a command can change: the document, the caret, the question, the view, the
/// status line.
fn state(app: &App) -> String {
    format!(
        "{:?}|{:?}|{:?}|{}|{}|{}|{:?}|{}",
        app.doc.document,
        app.doc.cursor,
        app.ask,
        app.doc.zoom,
        app.doc.page_view,
        app.doc.dirty(),
        app.message,
        app.printing().0
    )
}

/// A print service without a printer: enough for its dialog.
struct NoPrinter;

impl PrintPort for NoPrinter {
    fn printers(&self) -> Vec<Printer> {
        Vec::new()
    }

    fn add(&self, _address: &str) -> AddOutcome {
        AddOutcome::Declined
    }

    fn remove(&self, _id: u32) -> Vec<Printer> {
        Vec::new()
    }

    fn print(&self, _job: &PrintJob, _feed: Feed) -> PrintOutcome {
        PrintOutcome::NoPrinter
    }
}

/// A wide window with two words typed and ready for `cmd`: what it acts on is there.
fn ready(cmd: Cmd) -> App {
    let dir = areas(&format!("clicks-{cmd:?}"));
    let mut app = app(&dir);
    type_text(&mut app, "Hello world");
    match cmd {
        Cmd::Redo => press_cmd(&mut app, Cmd::Undo),
        Cmd::Print => app.set_printer(Some(Arc::new(NoPrinter))).unwrap(),
        Cmd::Normal => press_cmd(&mut app, Cmd::H1),
        Cmd::AlignStart => press_cmd(&mut app, Cmd::AlignCenter),
        Cmd::Outdent => press_cmd(&mut app, Cmd::Indent),
        Cmd::RowAdd | Cmd::RowDel | Cmd::ColAdd | Cmd::ColDel | Cmd::TableDel => {
            press_cmd(&mut app, Cmd::Table);
            assert!(app.doc.in_table());
            return app;
        }
        Cmd::PicBigger | Cmd::PicSmaller => {
            sample_png(&dir.join("documents/red.png"));
            press_cmd(&mut app, Cmd::Picture);
            answer_name(&mut app, "red.png");
            let at = app
                .doc
                .document
                .blocks
                .iter()
                .position(|b| matches!(b, ultar_office::doc::Block::Picture(_)))
                .unwrap();
            app.doc.set_pos(
                ultar_doc::state::Cursor {
                    block: at,
                    cell: None,
                    ch: 0,
                },
                false,
            );
            return app;
        }
        _ => {}
    }
    chord(&mut app, 'a');
    app
}

#[test]
fn every_tool_bar_button_has_an_effect() {
    let all = shown(Class::Wide);
    assert!(!all.contains(&Cmd::More), "everything fits on a wide bar");
    for cmd in all {
        let mut app = ready(cmd);
        let before = state(&app);
        press_cmd(&mut app, cmd);
        let after = state(&app);
        assert_ne!(before, after, "{cmd:?}: the click did nothing");
        // the questions are the ones the command is for
        let asked = app.ask.clone();
        match cmd {
            Cmd::Find => assert_eq!(asked, Some(Ask::Find)),
            Cmd::Color => assert_eq!(asked, Some(Ask::Color)),
            Cmd::Highlight => assert_eq!(asked, Some(Ask::Highlight)),
            Cmd::New | Cmd::Open => assert!(matches!(asked, Some(Ask::Unsaved { .. }))),
            Cmd::Save | Cmd::SaveAs | Cmd::Pdf | Cmd::Picture => {
                assert!(matches!(asked, Some(Ask::Name { .. })), "{cmd:?}")
            }
            _ => assert_eq!(asked, None, "{cmd:?} acts without a question"),
        }
        if matches!(cmd, Cmd::PicBigger | Cmd::PicSmaller) {
            assert_eq!(app.message, None, "{cmd:?} found its picture");
        }
    }
}

#[test]
fn new_with_unsaved_changes_saves_and_then_gives_the_new_document() {
    let dir = areas("clicks-new");
    // an unnamed document: "New" → "Save" → name → saved, then the new document
    let mut app = app(&dir);
    type_text(&mut app, "first");
    press_cmd(&mut app, Cmd::New);
    assert!(matches!(app.ask, Some(Ask::Unsaved { .. })));
    click_ok(&mut app);
    assert!(matches!(app.ask, Some(Ask::Name { .. })));
    answer_name(&mut app, "first");
    assert!(dir.join("documents/first.docx").exists());
    assert_eq!(app.ask, None);
    assert_eq!(
        app.doc.name(),
        None,
        "the new document the person asked for"
    );
    assert_eq!(text(&app, 0), "");
    // a named document: "New" → "Save" saves in place and gives the new document
    let mut app = common::app_with(
        &dir,
        ultar_doc::state::Doc::open(&dir.join("documents/first.docx")).unwrap(),
        ultar_i18n::Lang::En,
        ultar_ui::tokens::ThemeKind::Dark,
        (1280.0, 800.0),
    );
    type_text(&mut app, "more ");
    press_cmd(&mut app, Cmd::New);
    click_ok(&mut app);
    assert_eq!(app.ask, None);
    assert_eq!(app.doc.name(), None);
    let back = ultar_doc::state::Doc::open(&dir.join("documents/first.docx")).unwrap();
    assert_eq!(back.item_text(0, None).as_deref(), Some("more first"));
    // "Don't save" gives the new document without saving
    type_text(&mut app, "gone");
    press_cmd(&mut app, Cmd::New);
    click_cancel(&mut app);
    assert_eq!(text(&app, 0), "gone", "cancel keeps the text");
    press_cmd(&mut app, Cmd::New);
    let discard = app.nodes.discard.unwrap();
    click(&mut app, discard);
    assert_eq!(text(&app, 0), "");
}

#[test]
fn a_damaged_docx_is_called_damaged_not_an_unsupported_type() {
    let dir = areas("clicks-damaged");
    std::fs::write(dir.join("documents/broken.docx"), b"PK\x03\x04 not a zip").unwrap();
    let (doc, failed) = App::open(Some("files://documents/broken.docx"), &dir);
    let e = failed.expect("refused");
    assert_eq!(e.key(), "doc.reason.damaged");
    let mut app = common::app_with(
        &dir,
        doc,
        ultar_i18n::Lang::De,
        ultar_ui::tokens::ThemeKind::Light,
        (1280.0, 800.0),
    );
    app.open_failed(e).unwrap();
    let said = app
        .message
        .as_ref()
        .unwrap()
        .resolve(app.ui.translator())
        .into_owned();
    assert!(said.contains("beschädigt"), "{said}");
    assert_eq!(app.doc.name(), None, "an empty new document instead");
    // an .odt is still "not supported"
    std::fs::write(dir.join("documents/a.odt"), b"PK").unwrap();
    let (_, failed) = App::open(Some("files://documents/a.odt"), &dir);
    assert_eq!(failed.map(|e| e.key()), Some("doc.reason.unsupported"));
}
