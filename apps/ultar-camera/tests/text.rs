//! Text on paper in the document tab (OFFEN-PLAN 5.2b and 5.7): "Read text" offers what stands on
//! the sheet to be copied, and the words of scanned pages go into the PDF.
//! `ULTAR_CAMERA_OUT=<dir>` writes pictures of the window.
#![allow(clippy::unwrap_used)]

mod common;

use common::{find, key, middle, named, press, root, show, window, Cameras, Lens, DESK};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::ocr::Read;
use ultar_camera::app::{CameraApp, Notice, Wish};
use ultar_camera::frame::Frame;
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::event::Key;
use ultar_ui::widgets::Label;
use ultar_ui::Size;

const PHONE: Size = Size { w: 360.0, h: 760.0 };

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

/// What the text recognition of these tests was given, and what it waits for.
struct Desk {
    seen: Arc<Mutex<Vec<Vec<u8>>>>,
    /// One word lets it read one picture.
    go: Sender<()>,
}

/// Reads `lines` in every picture, each when it is let.
fn reading(lines: Vec<TextLine>) -> (Arc<Reader>, Desk) {
    let seen: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
    let (go, wait): (Sender<()>, Receiver<()>) = channel();
    let (keep, wait) = (Arc::clone(&seen), Mutex::new(wait));
    let reader = move |asked: Read| {
        keep.lock().unwrap().push(asked.data);
        match wait.lock().unwrap().recv() {
            Ok(()) => Ok(lines.clone()),
            Err(_) => Err(TextError::Failed),
        }
    };
    (Arc::new(reader), Desk { seen, go })
}

/// The document tab with a sheet in the picture.
fn document(name: &str, lang: Lang, size: Size) -> (CameraApp, Lens, Desk, PathBuf) {
    let dir = root(name);
    let cameras = Cameras::new(1);
    let (reader, desk) = reading(receipt());
    let app = window(&cameras, Places::in_areas(&dir), lang, size);
    let mut app = app.with_text(reader);
    assert!(
        find(&mut app, "camera.text").is_none(),
        "only for documents"
    );
    key_mode(&mut app);
    let lens = cameras.lens(0);
    show(&mut app, &lens, middle(640, 480));
    (app, lens, desk, dir)
}

fn key_mode(app: &mut CameraApp) {
    common::choose(app, "camera.mode", 2);
}

/// Looks at the window until `done`.
fn until(app: &mut CameraApp, done: impl Fn(&mut CameraApp) -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done(app) {
        assert!(Instant::now() < end, "it comes: {:?}", app.notice());
        std::thread::sleep(Duration::from_millis(3));
        app.poll(Instant::now()).unwrap();
    }
}

fn has_line(app: &mut CameraApp, text: &str) -> bool {
    named(app, &Label::data(text)).is_some()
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
fn the_text_of_the_sheet_is_copied() {
    let (mut app, _, desk, _) = document("sheet", Lang::En, DESK);
    press(&mut app, "camera.text");
    assert!(find(&mut app, "camera.text.title").is_some());
    common::dump(&mut app, "text-reading-en");
    // the keys stay with the dialog: no page is taken behind it
    key(&mut app, Key::Space);
    assert!(app.pages().is_empty());
    desk.go.send(()).unwrap();
    until(&mut app, |app| has_line(app, "Kaffee"));
    // it was given the sheet, straightened, without the table around it
    let seen = desk.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    let sheet = Frame::from_jpeg(&seen[0]).unwrap();
    assert!((300..340).contains(&sheet.w) && (220..260).contains(&sheet.h));
    let far = (sheet.w - 16, sheet.h - 16);
    let corners = [sheet.at(15, 15)[0], sheet.at(far.0, far.1)[0]];
    assert!(
        corners.iter().all(|v| *v > 200),
        "{corners:?} of {}×{}",
        sheet.w,
        sheet.h
    );
    let row = named(&mut app, &Label::data("4,20")).unwrap();
    common::act_at(
        &mut app,
        row,
        ultar_ui::event::ActionKind::Activated,
        Instant::now(),
    );
    assert_eq!(app.take_wish(), Some(Wish::Copy("4,20".into())));
    press(&mut app, "textscan.copy_table");
    let table = "Tee\t3,50\nKaffee\t4,20";
    assert_eq!(app.take_wish(), Some(Wish::Copy(table.into())));
    press(&mut app, "textscan.close");
    assert!(find(&mut app, "camera.text.title").is_none());
    assert!(find(&mut app, "camera.text").is_some());
}

#[test]
fn what_could_not_be_read_is_said_and_tried_again() {
    let (mut app, _, desk, _) = document("again", Lang::En, DESK);
    let Desk { seen, go } = desk;
    drop(go);
    press(&mut app, "camera.text");
    until(&mut app, |app| find(app, "textscan.again").is_some());
    press(&mut app, "textscan.again");
    until(&mut app, |app| find(app, "textscan.again").is_some());
    assert_eq!(seen.lock().unwrap().len(), 2);
    // without somebody who reads there is no button
    let cameras = Cameras::new(1);
    let dir = root("nobody");
    let mut app = common::desk(&cameras, Places::in_areas(&dir));
    key_mode(&mut app);
    assert!(find(&mut app, "camera.text").is_none());
}

#[test]
fn the_words_of_the_pages_go_into_the_file() {
    let (mut app, lens, desk, dir) = document("words", Lang::En, DESK);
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
    let (mut app, _, desk, dir) = document("now", Lang::En, DESK);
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
    let (mut app, _, _desk, dir) = document("leave", Lang::En, DESK);
    press(&mut app, "camera.scan");
    app.leave(Instant::now()).unwrap();
    assert!(!dir.join("documents/Scans").exists(), "nobody saved it");
    press(&mut app, "camera.finish");
    app.leave(Instant::now()).unwrap();
    assert_eq!(pdf_of(&dir).pages(), 1);
}

/// The window in three languages, on a desk and on a phone; on the phone nothing hangs out.
#[test]
fn the_text_stands_in_every_form() {
    for (lang, name) in [(Lang::Ar, "ar"), (Lang::En, "en"), (Lang::De, "de")] {
        for (size, form) in [(DESK, "desk"), (PHONE, "phone")] {
            let (mut app, _, desk, _) = document(&format!("{form}-{name}"), lang, size);
            common::dump(&mut app, &format!("document-{form}-{name}"));
            press(&mut app, "camera.text");
            desk.go.send(()).unwrap();
            until(&mut app, |app| has_line(app, "Kaffee"));
            common::dump(&mut app, &format!("text-{form}-{name}"));
            for part in ["textscan.close", "textscan.copy_table", "textscan.copy_all"] {
                let node = find(&mut app, part).unwrap();
                let place = app.ui.rect(node).unwrap();
                assert!(
                    place.x >= 0.0 && place.x + place.w <= size.w,
                    "{part}: {place:?}"
                );
                assert!(
                    place.y >= 0.0 && place.y + place.h <= size.h,
                    "{part}: {place:?}"
                );
            }
        }
    }
}
