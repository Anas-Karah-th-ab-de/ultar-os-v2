//! Blacking out parts of a document in the reader's window (OFFEN-PLAN 5.7): words are tapped,
//! areas drawn, the person is asked, and then what was there is in neither the document nor – once
//! saved – the file; until then it can be taken back. `ULTAR_PDF_OUT=<dir>` writes pictures.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::redact::{gone, ink};
use ultar_office::pdfedit::Blackout;
use ultar_pdf::app::App;
use ultar_ui::event::{Event, Key};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;

fn opened(test: &str, lang: Lang) -> (App, std::path::PathBuf) {
    let a = areas(test, &["plain3.pdf"]);
    let uri = Some("files://documents/plain3.pdf");
    let mut app = reader(uri, &a, lang, ThemeKind::Light, WIDE);
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    app.take_out();
    (app, a.join("documents").join("plain3.pdf"))
}

/// The first words of the first page and the boxes they are seen in.
fn words(app: &App, n: usize) -> Vec<(String, [f32; 4])> {
    let text = app.doc.text(0).expect("text");
    let words = text.words.iter().take(n);
    words.map(|w| (w.text.clone(), ink(w))).collect()
}

fn middle(app: &mut App, r: [f32; 4]) -> Point {
    app.rect_point(0, r).expect("on the page")
}

fn black_tool(app: &mut App) {
    press_button(app, "pdf.edit");
    press_button(app, "pdf.black");
}

fn done(app: &mut App) {
    // Enter alone takes nothing out: "Cancel" has the focus (board PdfBlackAsk)
    press_button(app, "pdf.black");
    assert!(app.edit_asking(), "the person is asked first");
    let marked = app.black_boxes().len();
    press(app, Key::Enter);
    assert!(!app.edit_asking() && !app.editing_busy());
    assert_eq!(app.black_boxes().len(), marked, "the marks stay");
    press_button(app, "pdf.black");
    press_button(app, "pdf.black");
    assert!(pump_until(app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.black.done"));
}

#[test]
fn a_tapped_word_leaves_the_document_and_the_file() {
    let (mut app, path) = opened("black-word", Lang::De);
    let original = std::fs::read(&path).expect("file");
    let first = words(&app, 2);
    ctrl(&mut app, 'f');
    type_text(&mut app, "secret");
    assert!(pump_until(&mut app, LIMIT, |a| a.hits().len() == 3));
    black_tool(&mut app);
    assert!(!can_press(&mut app, "pdf.black"), "nothing is marked yet");
    let at = middle(&mut app, first[0].1);
    drag(&mut app, at, at);
    assert_eq!(app.black_boxes().len(), 1);
    // a second tap takes the mark away, a third one brings it back
    drag(&mut app, at, at);
    assert!(app.black_boxes().is_empty());
    drag(&mut app, at, at);
    picture(&mut app, "black-marked-de");
    press_button(&mut app, "pdf.black");
    picture(&mut app, "black-ask-de");
    press_button(&mut app, "pdf.edit.cancel");
    // asked and not done: the mark stays
    assert_eq!(app.black_boxes().len(), 1);
    done(&mut app);
    assert!(app.unsaved());
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    assert_ne!(words(&app, 1)[0].0, first[0].0);
    assert_eq!(
        words(&app, 1)[0].0,
        first[1].0,
        "the word beside it can still be found"
    );
    assert!(
        pump_until(&mut app, LIMIT, |a| a.hits().len() == 2),
        "the open search looked again"
    );
    press(&mut app, Key::Escape);
    picture(&mut app, "black-done-de");
    let blackout = [Blackout {
        page: 0,
        boxes: vec![first[0].1],
    }];
    assert_eq!(
        std::fs::read(&path).expect("file"),
        original,
        "not saved yet"
    );
    ctrl(&mut app, 's');
    assert!(pump_until(&mut app, LIMIT, |a| !a.unsaved()));
    let saved = std::fs::read(&path).expect("file");
    assert!(gone(&saved, &blackout) && !gone(&original, &blackout));
    let revisions = saved.windows(9).filter(|w| *w == b"startxref").count();
    assert_eq!(revisions, 1, "no earlier revision stands in the file");
    // it can be taken back as long as the window is open
    ctrl(&mut app, 'z');
    assert!(pump_until(&mut app, LIMIT, |a| {
        a.doc.text(0).is_some_and(|t| t.words[0].text == first[0].0)
    }));
    assert_eq!(app.edited().map(|b| b.to_vec()), Some(original));
}

#[test]
fn an_area_is_drawn_with_the_pointer_or_a_finger() {
    let (mut app, _) = opened("black-area", Lang::En);
    let word = words(&app, 1)[0].1;
    black_tool(&mut app);
    let r = app.rect_area(0, word).expect("on the page");
    let from = Point::new(r.x - 6.0, r.y - 6.0);
    let to = Point::new(r.x + r.w + 6.0, r.y + r.h + 6.0);
    drag(&mut app, from, to);
    let boxes = app.black_boxes();
    assert_eq!(boxes.len(), 1);
    assert!(
        boxes[0].1[0] < word[0] && boxes[0].1[2] > word[2],
        "{boxes:?}"
    );
    // a finger draws a second one instead of moving the page
    let scroll = app.scroll_offset();
    let down = |pos| Event::TouchDown { id: 1, pos };
    let y = r.y + r.h + 60.0;
    for event in [
        down(Point::new(r.x, y)),
        Event::TouchMove {
            id: 1,
            pos: Point::new(r.x + 90.0, y + 40.0),
        },
        Event::TouchUp {
            id: 1,
            pos: Point::new(r.x + 90.0, y + 40.0),
        },
    ] {
        app.touch(event).expect("touch");
    }
    assert_eq!(app.black_boxes().len(), 2);
    assert_eq!(app.scroll_offset(), scroll);
    // Escape puts the tool away, with what was marked
    press(&mut app, Key::Escape);
    assert!(app.black_boxes().is_empty() && !app.unsaved());
}

#[test]
fn what_is_selected_is_marked_at_once() {
    let (mut app, _) = opened("black-selected", Lang::Ar);
    ctrl(&mut app, 'a');
    let before = app.selected_text().expect("selected");
    black_tool(&mut app);
    let (lines, words) = (before.lines().count(), before.split_whitespace().count());
    let boxes = app.black_boxes().len();
    assert!((lines..words).contains(&boxes), "{boxes} for {lines} lines");
    picture(&mut app, "black-selected-ar");
    done(&mut app);
    let doc = PdfDoc::open(app.edited().expect("bytes").to_vec()).expect("opens");
    assert_eq!(doc.page_text(0), "", "nothing is left on the page");
    assert!(
        !doc.page_text(1).is_empty(),
        "the other pages are as they were"
    );
}
