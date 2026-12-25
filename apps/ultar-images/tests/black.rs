//! Blacking out in the picture viewer (OFFEN-PLAN 5.7): the text is read (the service is a stand-in
//! here), words are tapped and areas drawn, and then their pixels are gone – from the picture shown
//! and from the file it is saved as; "Undo" brings them back while the window is open.
//! `ULTAR_IMAGES_SHOTS=<dir>` writes pictures of the window.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::sync::Arc;
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp};
use ultar_images::app_text::{TextCommand, TextState};
use ultar_images::decode;
use ultar_textscan::{Reader, TextLine};
use ultar_ui::event::{Event, Key};
use ultar_ui::{Point, Size};

const PAPER: [u8; 3] = [250, 250, 250];
const INK: [u8; 3] = [170, 20, 20];

/// A page of 800 x 400 with two lines of ink, "Konto 4711" and "Betrag", in `ultar_images`' way.
fn page() -> Root {
    let root = Root::new();
    let ink = |x: u32, y: u32| {
        let words = [(100, 100, 120), (240, 100, 100), (100, 250, 180)];
        let on = |(from, top, long): (u32, u32, u32)| {
            let inside = (from..from + long).contains(&x) && (top..top + 40).contains(&y);
            inside && (x / 6).is_multiple_of(2)
        };
        words.into_iter().any(on)
    };
    let page = image::RgbImage::from_fn(800, 400, |x, y| {
        image::Rgb(if ink(x, y) { INK } else { PAPER })
    });
    page.save(root.0.join(format!("{TRIP}/b.png"))).unwrap();
    root
}

fn lines() -> Vec<TextLine> {
    let line = |text: &str, y: u32, w: u32, places: &[f32]| TextLine {
        text: text.to_owned(),
        x: 100,
        y,
        w,
        h: 40,
        sure: 95,
        places: places.iter().map(|p| (p * 65535.0) as u16).collect(),
        ..TextLine::default()
    };
    // "Konto" on the left half of its line, "4711" on the right
    let first = [0.05, 0.15, 0.25, 0.35, 0.45, 0.54, 0.62, 0.73, 0.84, 0.95];
    vec![
        line("Konto 4711", 100, 240, &first),
        line("Betrag", 250, 180, &[]),
    ]
}

fn opened(root: &Root, lang: Lang, size: Size, lines: Vec<TextLine>) -> ImagesApp {
    let mut app = window(root, Some(B), lang, size);
    let reader: Arc<Reader> = Arc::new(move |_| Ok(lines.clone()));
    app.set_reader(reader).unwrap();
    app.command(Command::Text).unwrap();
    app.ui.layout();
    app
}

fn bar(app: &mut ImagesApp, command: TextCommand) {
    let node = app.text_button(command);
    press(app, node.unwrap_or_else(|| panic!("{command:?}")));
}

/// Where the point `x`, `y` of the picture lies in the window.
fn at(app: &mut ImagesApp, x: f32, y: f32) -> Point {
    app.ui.layout();
    let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
    let area = (r.w.round() as u32, r.h.round() as u32);
    let (u, v) = app.view().place(size_of(app), area, (x, y));
    Point::new(r.x + u, r.y + v)
}

fn tap(app: &mut ImagesApp, x: f32, y: f32) {
    let p = at(app, x, y);
    drag(app, p, p);
}

fn shot(app: &mut ImagesApp, name: &str) {
    let Ok(dir) = std::env::var("ULTAR_IMAGES_SHOTS") else {
        return;
    };
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
    let path = std::path::Path::new(&dir).join(format!("{name}.png"));
    std::fs::write(path, png.unwrap()).unwrap();
}

/// Whether the column at `x` shows ink somewhere in the row `y`.
fn inked(app: &ImagesApp, x: std::ops::Range<u32>, y: u32) -> bool {
    x.into_iter().any(|x| pixel(app, x, y)[..3] == INK)
}

#[test]
fn a_tapped_word_is_gone_from_the_picture_and_the_new_file() {
    let root = page();
    let mut app = opened(&root, Lang::De, WIDE, lines());
    shot(&mut app, "images-text-de");
    bar(&mut app, TextCommand::Black);
    assert_eq!(app.black_marks(), Some(0));
    let go = app.text_button(TextCommand::BlackOut).unwrap();
    assert!(app.ui.is_disabled(go), "nothing is marked yet");
    // the number, not the word beside it; a second tap takes the mark away
    tap(&mut app, 290.0, 120.0);
    assert_eq!(app.black_marks(), Some(1));
    tap(&mut app, 290.0, 120.0);
    assert_eq!(app.black_marks(), Some(0));
    tap(&mut app, 290.0, 120.0);
    assert!(app.take_copy().is_none(), "a tap copies nothing now");
    assert!(!app.ui.is_disabled(go));
    shot(&mut app, "images-black-marked-de");
    assert!(inked(&app, 240..340, 120), "only marked");
    bar(&mut app, TextCommand::BlackOut);
    assert_eq!((app.black_marks(), app.text()), (None, &TextState::Off));
    shot(&mut app, "images-black-done-de");
    // every pixel of the number is black, the word before it is as it was
    let gone = |x: u32, y: u32| pixel(&app, x, y) == [0, 0, 0, 255];
    assert!((240..340).all(|x| (100..140).all(|y| gone(x, y))));
    assert!(inked(&app, 100..220, 120) && inked(&app, 100..280, 270));
    // it is saved as a new file; the old one stays
    let old = std::fs::read(root.0.join(format!("{TRIP}/b.png"))).unwrap();
    let new = root.0.join(format!("{TRIP}/b (bearbeitet).png"));
    let file = std::fs::File::create_new(&new).unwrap();
    app.picked_save(ultar_pick::Kept::from(file), "b (bearbeitet).png");
    until(&mut app, "saved", |app| !app.saving());
    let saved = decode::decode(&std::fs::read(&new).unwrap()).unwrap();
    assert!((240..340).all(|x| (100..140).all(|y| saved.pixel(x, y) == [0, 0, 0, 255])));
    assert_eq!(
        std::fs::read(root.0.join(format!("{TRIP}/b.png"))).unwrap(),
        old
    );
    // "Undo" brings the picture back as long as the window is open
    app.command(Command::Undo).unwrap();
    assert!(inked(&app, 240..340, 120));
}

#[test]
fn an_area_is_drawn_also_on_a_turned_picture_and_with_a_finger() {
    let root = page();
    for (size, lang) in [(WIDE, Lang::En), (PHONE, Lang::Ar)] {
        let mut app = opened(&root, lang, size, Vec::new());
        app.command(Command::Turn).unwrap();
        // no text was found: an area can be blacked out all the same
        assert_eq!(app.text(), &TextState::Lines(Vec::new()));
        bar(&mut app, TextCommand::Black);
        let (from, to) = (at(&mut app, 90.0, 240.0), at(&mut app, 300.0, 300.0));
        if size == WIDE {
            drag(&mut app, from, to);
        } else {
            for event in [
                Event::TouchDown { id: 1, pos: from },
                Event::TouchMove { id: 1, pos: to },
                Event::TouchUp { id: 1, pos: to },
            ] {
                app.touch(event).unwrap();
            }
        }
        assert_eq!(app.black_marks(), Some(1));
        shot(&mut app, &format!("images-black-area-{}", lang.code()));
        bar(&mut app, TextCommand::BlackOut);
        // the picture is turned as before, its pixels are gone where the box was
        assert_eq!(app.view().turn, 1);
        assert_eq!(pixel(&app, 200, 270), [0, 0, 0, 255]);
        assert!(!inked(&app, 100..280, 270) && inked(&app, 100..220, 120));
    }
}

#[test]
fn two_fingers_zoom_and_escape_puts_the_marks_away() {
    let root = page();
    let mut app = opened(&root, Lang::Ar, PHONE, lines());
    bar(&mut app, TextCommand::Black);
    let (a, b) = (at(&mut app, 300.0, 200.0), at(&mut app, 500.0, 200.0));
    for event in [
        Event::TouchDown { id: 1, pos: a },
        Event::TouchDown { id: 2, pos: b },
        Event::TouchMove {
            id: 2,
            pos: Point::new(b.x + 40.0, b.y),
        },
        Event::TouchUp { id: 1, pos: a },
        Event::TouchUp {
            id: 2,
            pos: Point::new(b.x + 40.0, b.y),
        },
    ] {
        app.touch(event).unwrap();
    }
    assert_eq!(app.black_marks(), Some(0), "zooming marks nothing");
    tap(&mut app, 150.0, 270.0);
    assert_eq!(app.black_marks(), Some(1));
    key(&mut app, Key::Escape);
    assert_eq!(app.black_marks(), None);
    assert!(
        matches!(app.text(), TextState::Lines(l) if l.len() == 2),
        "the text stays"
    );
    assert!(inked(&app, 100..280, 270));
    // Enter does what the main button does
    bar(&mut app, TextCommand::Black);
    tap(&mut app, 150.0, 270.0);
    key(&mut app, Key::Enter);
    assert!(!inked(&app, 100..280, 270));
}

#[test]
fn a_slanted_line_is_outlined_and_found_as_it_lies() {
    // ten degrees clockwise: its box is higher than the line itself
    let slanted = TextLine {
        text: "schräg".to_owned(),
        x: 200,
        y: 100,
        w: 400,
        h: 110,
        sure: 90,
        turn: 100,
        high: 40,
        ..TextLine::default()
    };
    let root = page();
    let mut app = opened(&root, Lang::En, WIDE, vec![slanted.clone()]);
    shot(&mut app, "images-slanted-en");
    let [first, _, last, _] = slanted.corners();
    // inside the box but beside the line: nothing
    tap(&mut app, 580.0, 110.0);
    assert_eq!(app.take_copy(), None);
    tap(&mut app, (first.0 + last.0) / 2.0, (first.1 + last.1) / 2.0);
    assert_eq!(app.take_copy().as_deref(), Some("schräg"));
}

#[test]
fn the_text_bar_fits_a_phone() {
    let root = page();
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut app = opened(&root, lang, PHONE, lines());
        shot(&mut app, &format!("images-text-phone-{}", lang.code()));
        for command in [
            TextCommand::CopyAll,
            TextCommand::CopyTable,
            TextCommand::Black,
            TextCommand::Close,
        ] {
            let node = app.text_button(command).unwrap();
            let r = app.ui.rect(node).unwrap();
            let inside = r.x >= 0.0 && r.x + r.w <= PHONE.w && r.y + r.h <= PHONE.h;
            assert!(inside, "{lang:?} {command:?}: {r:?}");
        }
        // the picture still has most of the window
        let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
        assert!(r.h >= PHONE.h * 0.4, "{lang:?}: {r:?}");
    }
}
