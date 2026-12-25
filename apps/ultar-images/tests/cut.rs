//! Cutting a part out of a picture (OFFEN-PLAN 9.12): the frame with the pointer, a finger and
//! the keyboard, the proportions, "Undo", the new file, and that nothing cut is lost unasked.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use std::sync::atomic::Ordering;
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp};
use ultar_images::app_cut::CutCommand;
use ultar_images::app_leave::LeaveCommand;
use ultar_images::crop::Ratio;
use ultar_images::decode;
use ultar_images::view::Zoom;
use ultar_pick::Kept;
use ultar_ui::event::{ActionKind, Event, Key, PointerButton};
use ultar_ui::widgets::Label;
use ultar_ui::Point;

/// A window on a picture of 400 × 200 whose left half is red and whose right half is blue.
fn halves(lang: Lang, size: ultar_ui::Size) -> (Root, ImagesApp) {
    let root = trip();
    let halves = image::RgbImage::from_fn(400, 200, |x, _| {
        image::Rgb(if x < 200 { [200, 0, 0] } else { [0, 0, 200] })
    });
    halves.save(root.0.join(format!("{TRIP}/b.png"))).unwrap();
    let app = window(&root, Some(B), lang, size);
    (root, app)
}

/// Where the point `x`, `y` of the picture (as it is turned) lies in the window.
fn at(app: &mut ImagesApp, x: f32, y: f32) -> Point {
    app.ui.layout();
    let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
    let area = (r.w.round() as u32, r.h.round() as u32);
    let (u, v) = app.view().over(size_of(app), area, (x, y));
    Point::new(r.x + u, r.y + v)
}

fn cut(app: &mut ImagesApp, command: CutCommand) {
    let node = app.cut_button(command).unwrap();
    press(app, node);
}

#[test]
fn the_right_half_is_cut_out_and_comes_back() {
    let (_root, mut app) = halves(Lang::De, WIDE);
    click(&mut app, Command::More);
    assert!(app.more().contains(&Command::Cut) && !app.more().contains(&Command::Undo));
    key(&mut app, Key::Char('c'));
    assert!(app.cutting());
    assert_eq!(app.cut_frame(), Some((0, 0, 400, 200)));
    // the corners at the edges of the picture have room around them
    let corner = at(&mut app, 0.0, 0.0);
    assert!(corner.x >= 20.0);
    // the first edge pulled to the middle, then the last corner a little in
    let (from, to) = (at(&mut app, 0.0, 100.0), at(&mut app, 200.0, 30.0));
    drag(&mut app, from, to);
    assert_eq!(
        app.cut_frame(),
        Some((200, 0, 200, 200)),
        "an edge moves one way only"
    );
    let (from, to) = (at(&mut app, 400.0, 200.0), at(&mut app, 300.0, 100.0));
    drag(&mut app, from, to);
    assert_eq!(app.cut_frame(), Some((200, 0, 100, 100)));
    // moved whole, as far as the picture goes
    let (from, to) = (at(&mut app, 250.0, 50.0), at(&mut app, 380.0, 60.0));
    drag(&mut app, from, to);
    assert_eq!(app.cut_frame(), Some((300, 10, 100, 100)));
    shot(&mut app, "images-zuschneiden-de");
    cut(&mut app, CutCommand::Apply);
    assert!(!app.cutting());
    assert_eq!(
        (size_of(&app), pixel(&app, 0, 0)),
        ((100, 100), [0, 0, 200, 255])
    );
    assert_eq!(app.view().zoom, Zoom::Fit);
    // a cut of the cut, then both back
    key(&mut app, Key::Char('c'));
    let (from, to) = (at(&mut app, 100.0, 100.0), at(&mut app, 50.0, 40.0));
    drag(&mut app, from, to);
    key(&mut app, Key::Enter);
    assert_eq!(size_of(&app), (50, 40));
    key_with(&mut app, Key::Char('z'), ctrl());
    assert_eq!(size_of(&app), (100, 100));
    assert!(app.enabled(Command::Undo));
    // the last step back is the button of the message
    let toast = app.ui.root();
    act(&mut app, toast, ActionKind::ToastAction(4));
    assert_eq!(
        (size_of(&app), pixel(&app, 0, 0)),
        ((400, 200), [200, 0, 0, 255])
    );
    assert!(!app.enabled(Command::Undo));
}

#[test]
fn a_turned_picture_is_cut_as_it_is_seen() {
    let (_root, mut app) = halves(Lang::En, WIDE);
    key(&mut app, Key::Char('r'));
    key(&mut app, Key::Char('c'));
    // upright now: red above, blue below
    assert_eq!(app.cut_frame(), Some((0, 0, 200, 400)));
    let (from, to) = (at(&mut app, 100.0, 0.0), at(&mut app, 100.0, 250.0));
    drag(&mut app, from, to);
    assert_eq!(app.cut_frame(), Some((0, 250, 200, 150)));
    // turned once more the frame lies on the same part
    cut(&mut app, CutCommand::Turn);
    assert_eq!(app.cut_frame(), Some((0, 0, 150, 200)));
    cut(&mut app, CutCommand::Apply);
    // the picture keeps its own direction, and the window shows it turned by two quarters
    assert_eq!((size_of(&app), app.view().turn), ((150, 200), 2));
    assert_eq!(pixel(&app, 0, 0), [0, 0, 200, 255]);
    // cancelling takes back a turn made while cutting
    key(&mut app, Key::Char('c'));
    cut(&mut app, CutCommand::Turn);
    assert_eq!(app.view().turn, 3);
    key(&mut app, Key::Escape);
    assert_eq!((app.view().turn, app.cutting()), (2, false));
}

#[test]
fn proportions_keys_and_the_whole_picture() {
    let (_root, mut app) = halves(Lang::En, WIDE);
    key(&mut app, Key::Char('c'));
    let square = Ratio::ALL.iter().position(|r| *r == Ratio::Square).unwrap();
    let ratios = app.cut_ratios().unwrap();
    act(&mut app, ratios, ActionKind::Selected(square));
    assert_eq!(app.cut_frame(), Some((100, 0, 200, 200)));
    let (from, to) = (at(&mut app, 300.0, 200.0), at(&mut app, 240.0, 120.0));
    drag(&mut app, from, to);
    let (x, y, w, h) = app.cut_frame().unwrap();
    assert_eq!((x, y, w), (100, 0, h), "square, held at the other corner");
    assert!((135..=145).contains(&w), "{w}");
    // the arrows move it, with Ctrl by one pixel, with Shift they change its size
    key_with(&mut app, Key::ArrowDown, ctrl());
    key_with(&mut app, Key::ArrowRight, ctrl());
    assert_eq!(app.cut_frame(), Some((101, 1, w, h)));
    key(&mut app, Key::ArrowLeft);
    assert!(app.cut_frame().unwrap().0 < 101);
    key_with(&mut app, Key::ArrowDown, shift());
    let (.., taller) = app.cut_frame().unwrap();
    assert!(taller > h && app.cut_frame().unwrap().2 == taller);
    cut(&mut app, CutCommand::Whole);
    assert_eq!(
        app.cut_frame(),
        Some((100, 0, 200, 200)),
        "whole in its proportion"
    );
    let ratios = app.cut_ratios().unwrap();
    act(&mut app, ratios, ActionKind::Selected(0));
    assert_eq!(app.cut_frame(), Some((0, 0, 400, 200)));
    // nothing lies outside the frame: nothing is cut, and nobody is asked about it
    cut(&mut app, CutCommand::Apply);
    assert!(!app.enabled(Command::Undo) && app.may_close().unwrap());
}

#[test]
fn a_finger_holds_a_corner_from_further_away() {
    let (_root, mut app) = halves(Lang::Ar, PHONE);
    key(&mut app, Key::Char('c'));
    let corner = at(&mut app, 400.0, 200.0);
    let from = Point::new(corner.x + 18.0, corner.y + 18.0);
    let mid = at(&mut app, 200.0, 100.0);
    let to = Point::new(mid.x + 18.0, mid.y + 18.0);
    // the pointer does not reach the corner from there, a finger does
    drag(&mut app, from, to);
    assert_eq!(app.cut_frame(), Some((0, 0, 400, 200)));
    for event in [
        Event::TouchDown { id: 1, pos: from },
        Event::TouchDown { id: 2, pos: corner },
        Event::TouchMove { id: 1, pos: to },
        Event::TouchUp { id: 1, pos: to },
        Event::TouchMove { id: 2, pos: corner },
    ] {
        app.touch(event).unwrap();
    }
    assert_eq!(app.cut_frame(), Some((0, 0, 200, 100)));
}

#[test]
fn the_bars_fit_every_window_and_language() {
    for lang in [Lang::En, Lang::De, Lang::Ar] {
        for size in [WIDE, PHONE] {
            let (_root, mut app) = halves(lang, size);
            key(&mut app, Key::Char('c'));
            let (from, to) = (at(&mut app, 0.0, 0.0), at(&mut app, 90.0, 40.0));
            drag(&mut app, from, to);
            let mut nodes: Vec<_> = [
                CutCommand::Cancel,
                CutCommand::Turn,
                CutCommand::Whole,
                CutCommand::Apply,
            ]
            .map(|c| app.cut_button(c))
            .to_vec();
            nodes.push(app.cut_ratios());
            nodes.push(app.picture_node());
            assert_inside(&mut app, &nodes, &format!("{lang:?} {size:?}"));
            assert_eq!(shortened(&mut app), [""; 0], "{lang:?} {size:?}");
            shot(
                &mut app,
                &format!("images-zuschneiden-{}-{}", lang.code(), size.w),
            );
            // the longest name in the list leaves the commands their words too
            let picture = Ratio::ALL.iter().position(|r| *r == Ratio::Picture);
            let ratios = app.cut_ratios().unwrap();
            act(&mut app, ratios, ActionKind::Selected(picture.unwrap()));
            assert_eq!(shortened(&mut app), [""; 0], "{lang:?} {size:?}, like it");
            let apply = app.cut_button(CutCommand::Apply);
            assert_inside(&mut app, &[apply], &format!("{lang:?} {size:?}, like it"));
        }
    }
}

/// Cuts the first quarter out.
fn quarter(app: &mut ImagesApp) {
    key(app, Key::Char('c'));
    let (from, to) = (at(app, 400.0, 200.0), at(app, 200.0, 100.0));
    drag(app, from, to);
    key(app, Key::Enter);
    assert_eq!(size_of(app), (200, 100));
}

#[test]
fn a_cut_picture_is_not_left_without_a_question() {
    let (_root, mut app) = halves(Lang::De, WIDE);
    quarter(&mut app);
    // stepping on asks; "Cancel" stays with the picture
    key(&mut app, Key::ArrowRight);
    assert!(app.asks());
    shot(&mut app, "images-verlassen-de");
    // (no picker in this window: nothing can be saved, so that is not offered)
    assert!(app.answer(LeaveCommand::Save).is_none());
    // what lies behind the question is out of reach
    key(&mut app, Key::Char('r'));
    let pos = Point::new(450.0, 300.0);
    let button = PointerButton::Primary;
    app.pointer(Event::PointerDown { pos, button }).unwrap();
    assert_eq!(app.view().turn, 0);
    let cancel = app.answer(LeaveCommand::Cancel).unwrap();
    press(&mut app, cancel);
    assert!(!app.asks());
    assert_eq!(
        (size_of(&app), app.position().unwrap().0),
        ((200, 100), "b.png")
    );
    // closing asks too, and "Don't save" ends the window without another request
    assert!(!app.may_close().unwrap());
    assert!(app.asks() && !app.done());
    let drop = app.answer(LeaveCommand::Drop).unwrap();
    press(&mut app, drop);
    assert!(app.done());
    // stepping on without saving shows the next picture
    let (_root, mut app) = halves(Lang::De, WIDE);
    quarter(&mut app);
    click(&mut app, Command::Next);
    let drop = app.answer(LeaveCommand::Drop).unwrap();
    press(&mut app, drop);
    assert_eq!(app.position().unwrap().0, "c.bmp");
    assert!(
        app.may_close().unwrap(),
        "nothing of the cut is left to ask about"
    );
}

#[test]
fn the_new_file_holds_the_cut_as_it_was_seen_and_the_old_one_stays() {
    let (root, mut app) = halves(Lang::De, WIDE);
    let old = root.0.join(format!("{TRIP}/b.png"));
    let before = std::fs::read(&old).unwrap();
    quarter(&mut app);
    key(&mut app, Key::Char('r'));
    // the person chose the name and the place in the picker; the file comes open
    let new = root.0.join(format!("{TRIP}/b (bearbeitet).png"));
    let file = std::fs::File::create_new(&new).unwrap();
    app.picked_save(Kept::from(file), "b (bearbeitet).png");
    until(&mut app, "saved", |app| !app.saving());
    let saved = decode::decode(&std::fs::read(&new).unwrap()).unwrap();
    assert_eq!((saved.width, saved.height), (100, 200), "cut and turned");
    assert_eq!(saved.pixel(0, 0), [200, 0, 0, 255]);
    assert_eq!(std::fs::read(&old).unwrap(), before);
    // the window shows that file now, among the others of the folder
    until(&mut app, "found", |app| {
        app.position().unwrap().0 != "b.png"
    });
    assert_eq!(app.position(), Some(("b (bearbeitet).png", 2, 4)));
    assert!(app.may_close().unwrap(), "it is saved: nobody is asked");
    // the cut can still be taken back; the picture is the old one then
    key_with(&mut app, Key::Char('z'), ctrl());
    assert_eq!(size_of(&app), (400, 200));
}

#[test]
fn a_save_that_fails_says_so_and_keeps_the_cut() {
    let (root, mut app) = halves(Lang::En, WIDE);
    quarter(&mut app);
    // a file that cannot be written: handed over for reading only
    let path = root.0.join(format!("{TRIP}/b.png"));
    let read_only = std::fs::File::open(&path).unwrap();
    app.picked_save(Kept::from(read_only), "b.png");
    until(&mut app, "failed", |app| !app.saving());
    assert!(!app.ui.toasts().is_empty());
    assert!(!app.may_close().unwrap() && app.asks(), "still unsaved");
}

/// The person goes on cutting while the picture is being saved: what came later is not in the
/// file, so it is still asked about; the picture as it was saved is not.
#[test]
fn a_cut_made_during_the_save_is_not_taken_for_saved() {
    let (_root, mut app) = halves(Lang::De, WIDE);
    quarter(&mut app);
    let w = slow::World::new("images-later");
    w.hold.store(true, Ordering::Relaxed);
    app.picked_save(w.kept(), "b.png");
    key(&mut app, Key::Char('c'));
    let (from, to) = (at(&mut app, 200.0, 100.0), at(&mut app, 100.0, 50.0));
    drag(&mut app, from, to);
    key(&mut app, Key::Enter);
    assert_eq!(size_of(&app), (100, 50));
    assert!(app.saving());
    w.hold.store(false, Ordering::Relaxed);
    until(&mut app, "saved", |app| !app.saving());
    assert!(!app.may_close().unwrap() && app.asks());
    let cancel = app.answer(LeaveCommand::Cancel).unwrap();
    press(&mut app, cancel);
    key_with(&mut app, Key::Char('z'), ctrl());
    assert_eq!(size_of(&app), (200, 100));
    assert!(app.may_close().unwrap(), "this one is in the file");
}

/// A launcher that takes its time: a hint says that the picture is being saved, the next one
/// what became of it.
#[test]
fn a_save_that_takes_its_time_is_told_of() {
    let (_root, mut app) = halves(Lang::De, WIDE);
    quarter(&mut app);
    let w = slow::World::new("images-tell");
    w.hold.store(true, Ordering::Relaxed);
    app.picked_save(w.kept(), "b.png");
    let says = |app: &mut ImagesApp, key: &str| {
        let wanted = Some(Label::key_with(key, &[("name", "b.png")]));
        app.ui.a11y_tree().into_iter().any(|n| n.name == wanted)
    };
    until(&mut app, "told", |app| says(app, "images.saving"));
    assert!(app.saving());
    w.hold.store(false, Ordering::Relaxed);
    until(&mut app, "saved", |app| !app.saving());
    assert!(says(&mut app, "images.save.done") && !says(&mut app, "images.saving"));
}
