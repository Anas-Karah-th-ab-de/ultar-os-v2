//! Text on paper in the document tab (OFFEN-PLAN 5.7): the words of scanned pages go into the PDF.
//! ("Read text": `still.rs`.)
//! `ULTAR_CAMERA_OUT=<dir>` writes pictures of the window.
#![allow(clippy::unwrap_used)]

mod common;

use common::paper::{self, reading, until, Desk};
use common::{find, key, middle, press, root, show, Cameras, Lens, DESK};
use std::path::{Path, PathBuf};
use std::time::Instant;
use ultar_camera::app::{CameraApp, Notice};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_textscan::TextLine;
use ultar_ui::event::Key;

fn line(text: &str, x: u32, y: u32, w: u32) -> TextLine {
    TextLine {
        text: text.into(),
        x,
        y,
        w,
        h: 20,
        high: 20,
        ..TextLine::default()
    }
}

/// Two rows of a receipt in the pixels of the sheet.
fn receipt() -> Vec<TextLine> {
    vec![
        line("Tee", 20, 20, 40),
        line("3,50", 200, 20, 50),
        line("Kaffee", 20, 60, 70),
        line("4,20", 200, 60, 50),
    ]
}

/// The document tab with a sheet in the picture.
fn document(name: &str) -> (CameraApp, Lens, Desk, PathBuf) {
    let (reader, desk) = reading(|_| receipt());
    let picture = middle(640, 480);
    let (app, lens, dir) = paper::document(name, (Lang::En, DESK), picture, reader);
    (app, lens, desk, dir)
}

fn pdf_of(dir: &Path) -> PdfDoc {
    let mut files = std::fs::read_dir(dir.join("documents/Scans")).unwrap();
    let file = files.next().unwrap().unwrap().path();
    assert!(files.next().is_none(), "one file");
    PdfDoc::open(std::fs::read(file).unwrap()).unwrap()
}

fn words(doc: &PdfDoc, page: usize) -> Vec<String> {
    let words = doc.page_words(page);
    words.into_iter().map(|w| w.text).collect()
}

#[test]
fn without_somebody_who_reads_there_is_no_button() {
    let cameras = Cameras::new(1);
    let mut app = common::desk(&cameras, Places::in_areas(&root("nobody")));
    common::choose(&mut app, "camera.mode", 2);
    assert!(find(&mut app, "camera.text").is_none());
}

#[test]
fn the_words_of_the_pages_go_into_the_file() {
    let (mut app, lens, desk, dir) = document("words");
    for count in 1..=2 {
        show(&mut app, &lens, middle(640, 480));
        press(&mut app, "camera.scan");
        assert_eq!(app.notice(), &Notice::Page(count));
    }
    let (wide, high) = (app.pages()[0].w, app.pages()[0].h);
    press(&mut app, "camera.finish");
    assert_eq!(app.notice(), &Notice::Reading, "the text is still read");
    assert!(!dir.join("documents/Scans").exists());
    // no page is added while the document is about to be written
    key(&mut app, Key::Space);
    assert_eq!(app.pages().len(), 2);
    common::dump(&mut app, "document-waits-en");
    desk.go.send(()).unwrap();
    until(&mut app, |app| app.pages()[0].text.is_some());
    assert_eq!(app.notice(), &Notice::Reading, "the second page");
    desk.go.send(()).unwrap();
    until(&mut app, |app| matches!(app.notice(), Notice::Saved(_)));
    assert!(app.pages().is_empty());
    let doc = pdf_of(&dir);
    assert_eq!(doc.pages(), 2);
    assert_eq!(words(&doc, 0), ["Tee", "3,50", "Kaffee", "4,20"]);
    assert_eq!(words(&doc, 1), words(&doc, 0));
    assert_eq!(doc.search("kaffee", 9).len(), 2);
    // where it stands on the picture, which fills a lying sheet of A4 inside the margin
    let word = &doc.page_words(0)[2];
    let per = (595.0 - 36.0) / high as f32;
    let left = (842.0 - wide as f32 * per) / 2.0 + 20.0 * per;
    assert!((word.x0 - left).abs() < 2.0, "{} is about {left}", word.x0);
    assert!((word.x1 - left - 70.0 * per).abs() < 4.0, "{word:?}");
    let below = 595.0 - 18.0 - (60.0 + 20.0) * per;
    assert!(
        (word.y0 - below).abs() < 0.3 * 20.0 * per,
        "{word:?} above {below}"
    );
}

#[test]
fn nobody_has_to_wait_for_the_text() {
    let (mut app, _, desk, dir) = document("now");
    press(&mut app, "camera.scan");
    desk.go.send(()).unwrap();
    until(&mut app, |app| app.pages()[0].text.is_some());
    press(&mut app, "camera.scan");
    until(&mut app, |_| desk.seen.lock().unwrap().len() == 2);
    press(&mut app, "camera.finish");
    assert!(find(&mut app, "camera.finish").is_none());
    press(&mut app, "camera.finish.now");
    assert!(matches!(app.notice(), Notice::Saved(_)));
    let doc = pdf_of(&dir);
    assert_eq!(words(&doc, 0), ["Tee", "3,50", "Kaffee", "4,20"]);
    assert!(words(&doc, 1).is_empty(), "not read yet");
    // the answer that comes too late belongs to no page of the next document
    press(&mut app, "camera.scan");
    desk.go.send(()).unwrap();
    until(&mut app, |_| desk.seen.lock().unwrap().len() == 3);
    assert!(app.pages()[0].text.is_none());
}

#[test]
fn a_document_that_was_to_be_saved_outlives_the_window() {
    let (mut app, _, _desk, dir) = document("leave");
    press(&mut app, "camera.scan");
    app.leave(Instant::now()).unwrap();
    assert!(!dir.join("documents/Scans").exists(), "nobody saved it");
    press(&mut app, "camera.finish");
    app.leave(Instant::now()).unwrap();
    assert_eq!(pdf_of(&dir).pages(), 1);
}
