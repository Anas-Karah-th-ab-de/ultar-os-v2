//! "Read text" in the document tab (OFFEN-PLAN 5.17): the picture stands still, each line has its
//! frame on it, a tap copies one, dragging marks words across them – also on a sheet that lies
//! slanted, in Arabic, with a finger, the keyboard and a screen reader.
//! `ULTAR_CAMERA_OUT=<dir>` writes pictures of the window.
#![allow(clippy::unwrap_used)]

mod common;

use common::paper::{document, reading, receipt, until, Desk, Paper};
use common::{dump, find, key, named, press, show, Lens, DESK};
use std::time::{Duration, Instant};
use ultar_camera::app::{CameraApp, Wish};
use ultar_camera::frame::{fit, Frame};
use ultar_camera::scan::Plane;
use ultar_i18n::Lang;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::finger::HOLD;
use ultar_ui::snapshot::{render, Image};
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{A11yNode, Role};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};
const PHONE: Size = Size { w: 360.0, h: 760.0 };
/// How the sheet lies in the camera's upright picture.
const PICTURE: (u32, u32) = (720, 1080);
const SLANTED: [(f32, f32); 4] = [
    (130.0, 190.0),
    (610.0, 110.0),
    (650.0, 860.0),
    (70.0, 910.0),
];

/// The window with the text of a receipt on its still picture.
fn read(name: &str, lang: Lang, size: Size) -> (CameraApp, Lens, Desk, Paper) {
    let paper = Paper::written(lang, &receipt(lang));
    let on = paper.clone();
    let (reader, desk) = reading(move |page| on.read(page.w));
    let picture = paper.before(PICTURE.0, PICTURE.1, SLANTED);
    let (mut app, lens, _) = document(name, (lang, size), picture, reader);
    press(&mut app, "camera.text");
    desk.go.send(()).unwrap();
    until(&mut app, |app| {
        let node = find(app, "textscan.table").unwrap();
        !app.ui.is_disabled(node)
    });
    (app, lens, desk, paper)
}

/// The line `text` as a screen reader gets it.
fn said(app: &mut CameraApp, text: &str) -> A11yNode {
    let tree = app.ui.a11y_tree();
    let name = Some(Label::data(text));
    tree.into_iter().find(|n| n.name == name).unwrap()
}

/// Where the line `text` is in the window: `part` of the way from its left end (0) to its right.
fn on_word(app: &mut CameraApp, paper: &Paper, text: &str, part: f32) -> Point {
    let line = paper.lines.iter().find(|l| l.text == text).unwrap();
    let page = (line.x as f32 + line.w as f32 * part, line.middle().1);
    in_window(app, paper, page)
}

/// Where a place of the paper is in the window: it lies in the picture as its corners say, and the
/// picture lies in its area as large as it can.
fn in_window(app: &mut CameraApp, paper: &Paper, p: (f32, f32)) -> Point {
    let plane = Plane::of(&app.sheet().unwrap()).unwrap();
    let far = plane.under(app.sheet().unwrap().0[2]);
    let (w, h) = ((paper.frame.w - 1) as f32, (paper.frame.h - 1) as f32);
    let (x, y) = plane.on((p.0 / w * far.0, p.1 / h * far.1));
    let node = find(app, "camera.text.title").unwrap();
    app.ui.layout();
    let area = app.ui.rect(node).unwrap();
    let fit = fit(PICTURE, (area.w.round() as u32, area.h.round() as u32));
    let per = fit.w as f32 / PICTURE.0 as f32;
    Point::new(
        area.x + fit.x as f32 + x * per,
        area.y + fit.y as f32 + y * per,
    )
}

fn drag(app: &mut CameraApp, from: Point, to: Point) {
    let button = PointerButton::Primary;
    let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    app.pointer(Event::PointerDown { pos: from, button })
        .unwrap();
    app.pointer(Event::PointerMove { pos: middle }).unwrap();
    app.pointer(Event::PointerMove { pos: to }).unwrap();
    app.pointer(Event::PointerUp { pos: to, button }).unwrap();
}

fn tap(app: &mut CameraApp, pos: Point) {
    app.touch(Event::TouchDown { id: 1, pos }).unwrap();
    app.touch(Event::TouchUp { id: 1, pos }).unwrap();
}

fn copy(text: &str) -> Option<Wish> {
    Some(Wish::Copy(text.to_owned()))
}

fn shot(app: &mut CameraApp) -> Image {
    Image::from_canvas(&render(&mut app.ui).unwrap())
}

#[test]
fn the_picture_stands_still_and_a_tap_copies_the_line_there() {
    let (mut app, lens, desk, paper) = read("still", Lang::En, DESK);
    // it was given the sheet, straightened, without the table around it
    let seen = desk.seen.lock().unwrap().clone();
    let page = Frame::from_jpeg(&seen[0]).unwrap();
    let corners = [page.at(12, 12), page.at(page.w - 13, page.h - 13)];
    assert!(corners.iter().all(|p| p[0] > 200), "{corners:?}");
    // what the camera shows now is another picture: the window keeps the one that was read
    let before = shot(&mut app);
    show(&mut app, &lens, common::middle(640, 480));
    assert!(before.rgba == shot(&mut app).rgba, "it stands still");
    // the keys are the text's: no page is taken behind it
    key(&mut app, Key::Space);
    assert!(app.pages().is_empty());
    let at = on_word(&mut app, &paper, "Coffee", 0.5);
    drag(&mut app, at, at);
    assert_eq!(app.take_wish(), copy("Coffee"));
    // the bar says which line it was, for as long as a message is shown; nothing covers its buttons
    let told = Label::key_with("textscan.copied.text", &[("text", "Coffee")]);
    let node = named(&mut app, &told).unwrap();
    assert!(app.ui.toasts().is_empty());
    let role = |app: &mut CameraApp| {
        let tree = app.ui.a11y_tree();
        tree.into_iter().find(|n| n.id == node).unwrap().role
    };
    assert_eq!(role(&mut app), Role::Status, "it is heard, too");
    app.poll(Instant::now() + Duration::from_secs(5)).unwrap();
    assert!(named(&mut app, &told).is_none());
    let beside = Point::new(at.x, at.y + 25.0);
    drag(&mut app, beside, beside);
    assert_eq!(app.take_wish(), None);
    press(&mut app, "textscan.copy_all");
    let all = "Harbour Café\nTea with milk\n3.50\nCoffee\n4.20\nTotal\n7.70";
    assert_eq!(app.take_wish(), copy(all));
    press(&mut app, "textscan.table");
    let table = "Harbour Café\nTea with milk\t3.50\nCoffee\t4.20\nTotal\t7.70";
    assert_eq!(app.take_wish(), copy(table));
    // back to the camera
    press(&mut app, "textscan.close");
    assert!(find(&mut app, "textscan.close").is_none());
    assert_eq!(app.ui.focused(), find(&mut app, "camera.text"));
    assert!(before.rgba != shot(&mut app).rgba);
}

/// The frames lie on the picture as the sheet does, and the words between press and release are
/// marked, from one line to the next.
#[test]
fn dragging_marks_words_across_lines_of_a_slanted_sheet() {
    let (mut app, _, _, paper) = read("slanted", Lang::En, DESK);
    let accent = app.ui.env().palette().get(ColorRole::Accent);
    let accent = [accent.r, accent.g, accent.b];
    let line = paper.lines[1].clone();
    let edges = [
        (line.x as f32 + 30.0, line.y as f32),
        ((line.x + line.w) as f32 - 30.0, line.y as f32),
        ((line.x + line.w / 2) as f32, (line.y + line.h) as f32),
    ];
    let image = shot(&mut app);
    let mut heights = Vec::new();
    for p in edges {
        let at = in_window(&mut app, &paper, p);
        let near = (0..5).any(|d| {
            let row = (at.y as usize + d).saturating_sub(2);
            let i = (row * image.width as usize + at.x as usize) * 4;
            let seen = &image.rgba[i..i + 3];
            seen.iter().zip(accent).all(|(a, b)| a.abs_diff(b) < 40)
        });
        assert!(near, "the frame goes through {at:?}");
        heights.push(at.y);
    }
    let rises = heights[0] - heights[1];
    assert!(rises > 4.0, "it rises with the sheet: {heights:?}");
    // from "with" to "Coffee"
    let from = on_word(&mut app, &paper, "Tea with milk", 0.45);
    let to = on_word(&mut app, &paper, "Coffee", 0.5);
    drag(&mut app, from, to);
    assert_eq!(app.take_wish(), None, "marked, not copied yet");
    dump(&mut app, "still-marked-en");
    assert!(find(&mut app, "textscan.copy_all").is_none());
    press(&mut app, "textscan.copy");
    assert_eq!(app.take_wish(), copy("with milk\n3.50\nCoffee"));
    press(&mut app, "textscan.table");
    assert_eq!(app.take_wish(), copy("with milk\t3.50\nCoffee"));
}

#[test]
fn a_finger_marks_arabic_from_the_right() {
    let (mut app, _, _, paper) = read("arabic", Lang::Ar, PHONE);
    // a long press marks the word under it: the first one stands on the right
    let first = on_word(&mut app, &paper, "شاي بالنعناع", 0.9);
    let start = Instant::now();
    app.touch(Event::TouchDown { id: 1, pos: first }).unwrap();
    assert!(find(&mut app, "textscan.copy").is_none());
    app.poll(start + HOLD * 2).unwrap();
    app.touch(Event::TouchUp { id: 1, pos: first }).unwrap();
    press(&mut app, "textscan.copy");
    assert_eq!(app.take_wish(), copy("شاي"));
    // dragged on to the row below
    let to = on_word(&mut app, &paper, "قهوة", 0.5);
    let button = [
        Event::TouchDown { id: 2, pos: first },
        Event::TouchMove { id: 2, pos: to },
    ];
    for event in button {
        app.touch(event).unwrap();
    }
    app.touch(Event::TouchUp { id: 2, pos: to }).unwrap();
    dump(&mut app, "still-marked-ar");
    press(&mut app, "textscan.copy");
    assert_eq!(app.take_wish(), copy("شاي بالنعناع\n3.50\nقهوة"));
    // a tap copies the whole line, two fingers mark nothing
    tap(&mut app, first);
    assert_eq!(app.take_wish(), copy("شاي بالنعناع"));
    app.touch(Event::TouchDown { id: 3, pos: first }).unwrap();
    app.touch(Event::TouchDown { id: 4, pos: to }).unwrap();
    app.touch(Event::TouchUp { id: 3, pos: first }).unwrap();
    app.touch(Event::TouchUp { id: 4, pos: to }).unwrap();
    assert_eq!(app.take_wish(), None);
}

#[test]
fn the_keyboard_and_a_screen_reader_get_to_every_line() {
    let (mut app, _, _, paper) = read("keys", Lang::De, DESK);
    let picture = find(&mut app, "camera.text.title");
    assert_eq!(app.ui.focused(), picture, "the keys are the picture's");
    for _ in 0..2 {
        key(&mut app, Key::ArrowDown);
    }
    assert!(said(&mut app, "Tee mit Milch").state.focused);
    key(&mut app, Key::Enter);
    assert_eq!(app.take_wish(), copy("Tee mit Milch"));
    let event = Event::Key {
        key: Key::Char('a'),
        modifiers: CTRL,
    };
    app.key(event, common::WALL, Instant::now()).unwrap();
    assert!(find(&mut app, "textscan.copy").is_some());
    // every line lies where it is seen, and its press copies it
    let line = said(&mut app, "Kaffee");
    let at = on_word(&mut app, &paper, "Kaffee", 0.5);
    let middle = line.rect.center();
    let far = (middle.x - at.x).hypot(middle.y - at.y);
    assert!(far < 6.0, "{middle:?} {at:?}");
    app.ui.a11y_press(line.id, line.part);
    let pressed = app.ui.take_actions();
    app.actions(pressed, common::WALL, Instant::now()).unwrap();
    assert_eq!(app.take_wish(), copy("Kaffee"));
    // Escape takes the marks away, then it goes back to the camera
    key(&mut app, Key::Escape);
    assert!(find(&mut app, "textscan.copy_all").is_some());
    key(&mut app, Key::Escape);
    assert!(find(&mut app, "camera.text").is_some());
}

#[test]
fn what_could_not_be_read_is_said_and_the_same_picture_tried_again() {
    let paper = Paper::written(Lang::En, &receipt(Lang::En));
    let (reader, Desk { seen, go }) = reading(|_| Vec::new());
    let picture = paper.before(PICTURE.0, PICTURE.1, SLANTED);
    let (mut app, lens, _) = document("again", (Lang::En, DESK), picture, reader);
    press(&mut app, "camera.text");
    assert!(find(&mut app, "textscan.reading").is_some());
    let wait = find(&mut app, "textscan.copy_all").unwrap();
    assert!(app.ui.is_disabled(wait), "there is nothing to copy yet");
    dump(&mut app, "still-reading-en");
    go.send(()).unwrap();
    until(&mut app, |app| find(app, "textscan.none").is_some());
    assert!(find(&mut app, "textscan.copy_all").is_none());
    press(&mut app, "textscan.close");
    drop(go);
    press(&mut app, "camera.text");
    until(&mut app, |app| find(app, "textscan.again").is_some());
    // the camera looks elsewhere meanwhile
    show(&mut app, &lens, common::middle(640, 480));
    press(&mut app, "textscan.again");
    until(&mut app, |app| find(app, "textscan.again").is_some());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen[1] == seen[2], "the picture that stands still");
}

/// The window in three languages, on a desk and on a phone, upright and on its side: the picture is
/// whole, the bar beside it, and nothing hangs out.
#[test]
fn the_text_stands_in_every_form() {
    let side = Size::new(PHONE.h, PHONE.w - 10.0);
    for (lang, name) in [(Lang::Ar, "ar"), (Lang::En, "en"), (Lang::De, "de")] {
        for (size, form) in [(DESK, "desk"), (PHONE, "phone"), (side, "side")] {
            let (mut app, _, _, _) = read(&format!("{form}-{name}"), lang, size);
            dump(&mut app, &format!("still-{form}-{name}"));
            app.ui.layout();
            let picture = find(&mut app, "camera.text.title").unwrap();
            let picture = app.ui.rect(picture).unwrap();
            let least = if form == "side" { 0.7 } else { 0.8 };
            assert!(picture.h >= size.h * least, "{form}-{name}: {picture:?}");
            for part in ["textscan.close", "textscan.table", "textscan.copy_all"] {
                let node = find(&mut app, part).unwrap();
                let place = app.ui.rect(node).unwrap();
                let (right, bottom) = (place.x + place.w, place.y + place.h); // physical
                assert!(place.x >= 0.0 && right <= size.w, "{part}: {place:?}"); // physical
                assert!(place.y >= 0.0 && bottom <= size.h, "{part}: {place:?}");
                let above = bottom <= picture.y + 0.5;
                let below = place.y >= picture.y + picture.h - 0.5;
                assert!(if form == "desk" { above } else { below }, "{form}-{name}");
            }
            // with marks the bar says something else: the picture keeps its place
            let all = Event::Key {
                key: Key::Char('a'),
                modifiers: CTRL,
            };
            app.key(all, common::WALL, Instant::now()).unwrap();
            assert!(find(&mut app, "textscan.copy").is_some());
            app.ui.layout();
            let node = find(&mut app, "camera.text.title").unwrap();
            assert_eq!(app.ui.rect(node).unwrap(), picture, "{form}-{name}");
            let total = receipt(lang)[3][1];
            assert!(named(&mut app, &Label::data(total)).is_some());
        }
    }
}
