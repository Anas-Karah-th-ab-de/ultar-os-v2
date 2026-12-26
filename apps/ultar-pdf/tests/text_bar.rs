//! The text bar of the reader (OFFEN-PLAN 5.2b, 5.7): a scanned document – pages that are pictures
//! – is read by the text recognition service (here a stand-in), can then be searched, copied and
//! copied as a table, and "Save" keeps the text in the file. `ULTAR_PDF_OUT=<dir>` writes pictures.

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_pdf::app::App;
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

/// A document of `pages` scanned pages of 400×300 points (bars where text would be) and a last one
/// with nothing on it.
fn scanned(pages: usize) -> Vec<u8> {
    let mut pdf = ultar_office::pdfout::Pdf::new();
    for _ in 0..pages {
        let p = pdf.add_page(400.0, 300.0);
        let page = pdf.page(p).expect("page");
        for (y, left, right) in [(40.0, 100.0, 80.0), (80.0, 60.0, 60.0)] {
            page.fill_rect(40.0, y, left, 14.0, [40, 40, 40]);
            page.fill_rect(240.0, y, right, 14.0, [40, 40, 40]);
        }
    }
    pdf.add_page(400.0, 300.0);
    pdf.finish()
}

/// What the service would read on such a page (the picture has 200 dots per inch: 1111×833).
fn receipt(words: [&str; 4]) -> Vec<TextLine> {
    let places = [
        (111, 111, 278),
        (667, 111, 222),
        (111, 222, 167),
        (667, 222, 167),
    ];
    let line = |(text, (x, y, w)): (&str, (u32, u32, u32))| TextLine {
        text: text.to_owned(),
        x,
        y,
        w,
        h: 39,
        sure: 95,
        ..TextLine::default()
    };
    words.into_iter().zip(places).map(line).collect()
}

fn opened(test: &str, bytes: &[u8], lang: Lang, service: Arc<Reader>) -> (App, PathBuf) {
    let a = areas(test, &[]);
    let path = a.join("documents").join("scan.pdf");
    std::fs::create_dir_all(a.join("documents")).expect("folder");
    std::fs::write(&path, bytes).expect("file");
    let uri = "files://documents/scan.pdf";
    let mut app = reader(Some(uri), &a, lang, ThemeKind::Light, WIDE);
    app.set_reader(Some(service)).expect("reader");
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    app.take_out();
    (app, path)
}

fn service(answer: Result<Vec<TextLine>, TextError>) -> (Arc<Reader>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let read: Arc<Reader> = Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        answer.clone()
    });
    (read, calls)
}

#[test]
fn a_scanned_document_is_read_searched_copied_and_saved() {
    let (read, calls) = service(Ok(receipt(["Rechnung 4711", "Betrag", "Tee", "3,50"])));
    let original = scanned(2);
    let (mut app, path) = opened("text-scan", &original, Lang::De, read);
    press_button(&mut app, "pdf.text");
    assert!(says(&mut app, "pdf.text.picture"));
    assert!(
        !can_press(&mut app, "pdf.text.copy"),
        "there is nothing to copy"
    );
    picture(&mut app, "text-bar-scan-de");
    press_button(&mut app, "pdf.text.scan");
    assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.text.found"));
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "the empty page is not asked for"
    );
    assert!(pump_until(&mut app, LIMIT, |a| a
        .doc
        .text(0)
        .is_some_and(|t| !t.is_empty())));
    // (the bar notices that the page has text now)
    app.poll().expect("poll");
    press_button(&mut app, "pdf.text.copy");
    assert_eq!(copied(&mut app), ["Rechnung 4711 Betrag\nTee 3,50"]);
    press_button(&mut app, "pdf.text.copy_table");
    assert_eq!(copied(&mut app), ["Rechnung 4711\tBetrag\nTee\t3,50"]);
    ctrl(&mut app, 'a');
    app.poll().expect("poll");
    picture(&mut app, "text-bar-selected-de");
    // it can be searched on both pages
    ctrl(&mut app, 'f');
    type_text(&mut app, "4711");
    assert!(
        pump_until(&mut app, LIMIT, |a| a.hits().len() == 2),
        "{:?}",
        app.hits()
    );
    assert!(app.unsaved(), "the text is not in the file yet");
    press_button(&mut app, "pdf.edit.save");
    assert!(pump_until(&mut app, LIMIT, |a| !a.unsaved()));
    let saved = std::fs::read(&path).expect("file");
    assert!(
        saved.starts_with(&original),
        "one update at the end of the file"
    );
    let doc = PdfDoc::open(saved).expect("opens");
    let lines: Vec<String> = doc.page_lines(1).into_iter().map(|l| l.text).collect();
    assert_eq!(lines, ["Rechnung 4711 Betrag", "Tee 3,50"]);
    // taken back it is a picture again (the search is closed first, its field has an undo itself)
    press(&mut app, Key::Escape);
    ctrl(&mut app, 'z');
    let empty = |a: &App| a.doc.text(0).is_some_and(|t| t.is_empty());
    assert!(pump_until(&mut app, LIMIT, empty));
}

#[test]
fn the_bar_says_why_nothing_was_read() {
    for (answer, key) in [
        (Err(TextError::NoModels), "textscan.error.models"),
        (Err(TextError::NoService), "textscan.error.service"),
        (Err(TextError::Resting), "textscan.error.resting"),
        (Ok(Vec::new()), "pdf.text.none"),
    ] {
        let (read, _) = service(answer);
        let (mut app, _) = opened("text-why", &scanned(1), Lang::En, read);
        press_button(&mut app, "pdf.text");
        press_button(&mut app, "pdf.text.scan");
        assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
        assert_eq!(app.edit_status(), Some(key));
        assert!(says(&mut app, key) && !app.unsaved());
    }
    // a document whose pages all have text needs no reading; without a service there is no button
    let (read, calls) = service(Ok(Vec::new()));
    let plain = std::fs::read(fixture("plain3.pdf")).expect("fixture");
    let (mut app, _) = opened("text-has", &plain, Lang::En, read);
    press_button(&mut app, "pdf.text");
    assert!(says(&mut app, "pdf.text.hint"));
    press_button(&mut app, "pdf.text.scan");
    assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.text.all_have"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    app.set_reader(None).expect("no reader");
    assert!(button_of(&mut app, "pdf.text.scan").is_none());
}

#[test]
fn stopping_keeps_what_was_read() {
    // the second page is held until the person had enough
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    let calls = AtomicUsize::new(0);
    let read: Arc<Reader> = Arc::new(move |_| {
        if calls.fetch_add(1, Ordering::SeqCst) == 1 {
            let _ = wait.lock().expect("lock").recv();
        }
        Ok(receipt(["eins", "zwei", "drei", "vier"]))
    });
    let (mut app, _) = opened("text-stop", &scanned(4), Lang::Ar, read);
    press_button(&mut app, "pdf.text");
    press_button(&mut app, "pdf.text.scan");
    // says how far it is: the second of the five pages without text (the last one is empty)
    let how = [("page", "2"), ("pages", "5")];
    let second = ultar_ui::widgets::Label::key_with("pdf.text.reading", &how);
    let end = std::time::Instant::now() + LIMIT;
    loop {
        app.poll().expect("poll");
        let tree = app.ui.a11y_tree();
        if tree.iter().any(|n| n.name.as_ref() == Some(&second)) {
            break;
        }
        assert!(std::time::Instant::now() < end, "the second page is said");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    picture_now(&mut app, "text-bar-reading-ar");
    // what waits for the reading stays in its place (board PdfTextReading)
    for key in ["pdf.text.copy", "pdf.text.copy_table", "pdf.edit.save"] {
        let there = button_of(&mut app, key).is_some();
        assert!(there && !can_press(&mut app, key), "{key}");
    }
    assert!(can_press(&mut app, "pdf.text.close"));
    press_button(&mut app, "pdf.text.stop");
    go.send(()).expect("the page goes on");
    assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.text.found"));
    let bytes = app.edited().expect("bytes").to_vec();
    let doc = PdfDoc::open(bytes).expect("opens");
    let read: Vec<bool> = (0..4).map(|p| !doc.page_lines(p).is_empty()).collect();
    assert_eq!(read, [true, true, false, false]);
}

/// A picture of the window while something is under way.
fn picture_now(app: &mut App, name: &str) {
    let Some(dir) = std::env::var_os("ULTAR_PDF_OUT") else {
        return;
    };
    let canvas = ultar_ui::snapshot::render(&mut app.ui).expect("render");
    let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
    let path = std::path::Path::new(&dir).join(format!("{name}.png"));
    std::fs::write(path, png.expect("png")).expect("write");
}

#[test]
fn wide_gaps_make_cells_and_arabic_rows_begin_on_the_right() {
    use ultar_office::pdf::{Line, Word};
    use ultar_pdf::text::PageText;
    let word = |text: &str, x0: f32, x1: f32, y: f32| Word {
        text: text.to_owned(),
        x0,
        y0: y,
        x1,
        y1: y + 10.0,
    };
    let line = |words: Vec<Word>| Line {
        text: String::new(),
        x0: 0.0,
        y0: words[0].y0,
        x1: 0.0,
        y1: words[0].y1,
        words,
    };
    let german = vec![
        word("Tee", 10.0, 30.0, 50.0),
        word("grün", 33.0, 55.0, 50.0),
        word("3,50", 90.0, 110.0, 50.0),
    ];
    let arabic = vec![
        word("شاي", 90.0, 110.0, 30.0),
        word("أخضر", 65.0, 86.0, 30.0),
        word("٣٫٥٠", 10.0, 30.0, 30.0),
    ];
    let page = PageText::new(&[line(german), line(arabic)]);
    assert_eq!(page.table(0, 5), "Tee grün\t3,50\nشاي أخضر\t٣٫٥٠");
    assert_eq!(page.table(2, 1), "grün\t3,50");
}
