//! How a picture is taken (OFFEN-PLAN 9.11): the zoom, the self-timer, several cameras, fingers,
//! and a window that fits a phone.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::time::{Duration, Instant};
use ultar_camera::app::{CameraApp, Notice};
use ultar_camera::frame::Frame;
use ultar_camera::source::Fault;
use ultar_camera::store::Places;
use ultar_camera::zoom::Zoom;
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

const PHONE: Size = Size { w: 360.0, h: 760.0 };
const SIDEWAYS: Size = Size { w: 760.0, h: 360.0 };

fn photos(dir: &std::path::Path) -> Vec<(String, Frame)> {
    let folder = std::fs::read_dir(dir.join("media-pictures/Kamera"));
    let mut all: Vec<_> = folder
        .into_iter()
        .flatten()
        .map(|e| e.unwrap())
        .map(|e| {
            let jpeg = std::fs::read(e.path()).unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            (name, Frame::from_jpeg(&jpeg).unwrap())
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

#[test]
fn the_middle_of_the_picture_is_shown_and_taken() {
    let dir = root("zoom");
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::in_areas(&dir));
    let lens = cameras.lens(0);
    show(&mut app, &lens, middle(640, 480));
    choose(&mut app, "camera.zoom", 1);
    assert_eq!(app.zoom(), Zoom::Two);
    show(&mut app, &lens, middle(640, 480));
    press(&mut app, "camera.shoot");
    let taken = photos(&dir);
    let (_, photo) = &taken[0];
    assert_eq!((photo.w, photo.h), (320, 240), "the middle half");
    assert!(photo.at(3, 3)[0] > 200, "the light part alone");
    // keys and the wheel take the same steps, and end at both ends
    key(&mut app, Key::Char('+'));
    key(&mut app, Key::Char('+'));
    assert_eq!(app.zoom(), Zoom::Four);
    key(&mut app, Key::Char('-'));
    assert_eq!(app.zoom(), Zoom::Two);
    let area = find(&mut app, "camera.picture").unwrap();
    app.ui.layout();
    let pos = app.ui.rect(area).unwrap().center();
    app.pointer(Event::Scroll { pos, lines: 0.4 }).unwrap();
    assert_eq!(app.zoom(), Zoom::Two, "not a full line yet");
    app.pointer(Event::Scroll { pos, lines: 0.7 }).unwrap();
    assert_eq!(app.zoom(), Zoom::One);
    let beside = Point::new(2.0, 2.0);
    let turn = Event::Scroll {
        pos: beside,
        lines: -3.0,
    };
    app.pointer(turn).unwrap();
    assert_eq!(app.zoom(), Zoom::One, "not over the picture");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A film keeps the part and the size it began with: every picture in it is the middle.
#[test]
fn a_film_is_zoomed_from_its_first_to_its_last_picture() {
    let dir = root("film");
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::in_areas(&dir));
    let lens = cameras.lens(0);
    choose(&mut app, "camera.mode", 1);
    choose(&mut app, "camera.zoom", 1);
    show(&mut app, &lens, middle(640, 480));
    press(&mut app, "camera.record");
    assert!(app.recording());
    let zoom = find(&mut app, "camera.zoom").unwrap();
    assert!(app.ui.is_disabled(zoom));
    key(&mut app, Key::Char('+'));
    assert_eq!(app.zoom(), Zoom::Two, "not while it records");
    for _ in 0..3 {
        show(&mut app, &lens, middle(640, 480));
    }
    press(&mut app, "camera.stop");
    let folder = std::fs::read_dir(dir.join("media-videos/Kamera")).unwrap();
    let file = folder.map(|e| e.unwrap().path()).next().unwrap();
    let avi = std::fs::read(file).unwrap();
    let number = |at: usize| u32::from_le_bytes(avi[at..at + 4].try_into().unwrap());
    assert_eq!((number(48), number(64), number(68)), (3, 320, 240));
    let first = avi.windows(4).position(|w| w == b"00dc").unwrap() + 8;
    let picture = Frame::from_jpeg(&avi[first..]).unwrap();
    assert_eq!((picture.w, picture.h), (320, 240));
    assert!(picture.at(3, 3)[0] > 200);
    std::fs::remove_dir_all(dir).unwrap();
}

fn at(app: &mut CameraApp, now: Instant) -> Notice {
    app.poll(now).unwrap();
    app.notice().clone()
}

#[test]
fn the_self_timer_counts_and_then_takes_the_photo() {
    let dir = root("timer");
    let cameras = Cameras::new(2);
    let mut app = desk(&cameras, Places::in_areas(&dir));
    show(&mut app, &cameras.lens(0), middle(640, 480));
    choose(&mut app, "camera.timer", 1);
    let start = Instant::now();
    let shoot = find(&mut app, "camera.shoot").unwrap();
    act_at(&mut app, shoot, ActionKind::Activated, start);
    assert_eq!(app.notice(), &Notice::Counting(3));
    assert!(app.counting() && photos(&dir).is_empty());
    dump(&mut app, "timer");
    for key in ["camera.next", "camera.gallery", "camera.timer"] {
        let node = find(&mut app, key).unwrap();
        assert!(app.ui.is_disabled(node), "{key}");
    }
    let later = |ms| start + Duration::from_millis(ms);
    assert_eq!(at(&mut app, later(900)), Notice::Counting(3));
    assert_eq!(at(&mut app, later(1100)), Notice::Counting(2));
    assert_eq!(at(&mut app, later(2900)), Notice::Counting(1));
    assert!(photos(&dir).is_empty());
    // the name says when it was taken, not when the button was pressed
    let name = "Foto_2026-12-01_14-03-12.jpg";
    assert_eq!(at(&mut app, later(3000)), Notice::Saved(name.into()));
    let taken = photos(&dir);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].0, name);
    assert_eq!(at(&mut app, later(9000)), Notice::Saved(name.into()));
    assert_eq!(photos(&dir).len(), 1, "one photo");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_self_timer_is_stopped_by_the_button_escape_or_another_tab() {
    let dir = root("timer-stop");
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::in_areas(&dir));
    show(&mut app, &cameras.lens(0), middle(640, 480));
    choose(&mut app, "camera.timer", 1);
    for stop in 0..4 {
        press(&mut app, "camera.shoot");
        assert!(app.counting());
        match stop {
            0 => press(&mut app, "camera.timer.stop"),
            1 => key(&mut app, Key::Escape),
            2 => key(&mut app, Key::Space),
            _ => choose(&mut app, "camera.mode", 2),
        }
        assert!(!app.counting(), "{stop}");
        assert_eq!(app.notice(), &Notice::Ready);
        app.poll(Instant::now() + Duration::from_secs(20)).unwrap();
        assert!(photos(&dir).is_empty(), "{stop}");
    }
    // the camera goes away while it counts: no photo of the last picture
    choose(&mut app, "camera.mode", 0);
    press(&mut app, "camera.shoot");
    cameras.lens(0).end.set(Some(Fault::Denied));
    app.poll(Instant::now()).unwrap();
    assert!(!app.counting() && app.fault() == Some(Fault::Denied));
    assert!(photos(&dir).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A camera is plugged in, and the timer has run down, while a button is held: the window waits,
/// the button does what it says, and then the window shows the news.
#[test]
fn what_happens_while_a_button_is_held_waits_for_the_release() {
    let dir = root("held");
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::in_areas(&dir));
    show(&mut app, &cameras.lens(0), middle(640, 480));
    let release = hold(&mut app, "camera.gallery");
    cameras.all.borrow_mut().push(Lens::default());
    app.poll(Instant::now()).unwrap();
    assert!(find(&mut app, "camera.next").is_none());
    let actions = app.ui.handle(release).actions;
    app.actions(actions, WALL, Instant::now()).unwrap();
    assert!(app.gallery_open());
    app.show_gallery(false).unwrap();
    app.poll(Instant::now()).unwrap();
    assert!(find(&mut app, "camera.next").is_some());
    // the button that stops the timer is pressed in its last second: no photo
    choose(&mut app, "camera.timer", 1);
    press(&mut app, "camera.shoot");
    let release = hold(&mut app, "camera.timer.stop");
    app.poll(Instant::now() + Duration::from_secs(20)).unwrap();
    let actions = app.ui.handle(release).actions;
    app.actions(actions, WALL, Instant::now()).unwrap();
    app.poll(Instant::now() + Duration::from_secs(20)).unwrap();
    assert!(!app.counting() && photos(&dir).is_empty());
    // an open list does not keep the photo waiting, only the window
    choose(&mut app, "camera.timer", 1);
    press(&mut app, "camera.shoot");
    let node = find(&mut app, "camera.zoom").unwrap();
    app.ui.focus(node).unwrap();
    let modifiers = Modifiers::NONE;
    let keyed = |key| Event::Key { key, modifiers };
    app.ui.handle(keyed(Key::Space));
    assert!(app.ui.is_open(node));
    app.poll(Instant::now() + Duration::from_secs(20)).unwrap();
    assert_eq!(photos(&dir).len(), 1);
    assert!(app.ui.is_open(node) && app.shots().is_empty());
    app.ui.handle(keyed(Key::Escape));
    app.poll(Instant::now()).unwrap();
    assert_eq!(app.shots().len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The next camera is opened before the one in use is let go: a permission for "only this time"
/// ends with the last stream of the app (`ultar-camerad`).
#[test]
fn another_camera_takes_over_while_the_first_still_runs() {
    let cameras = Cameras::new(2);
    let mut app = desk(&cameras, Places::default());
    show(&mut app, &cameras.lens(0), middle(640, 480));
    assert_eq!(app.camera(), (0, 2));
    dump(&mut app, "two-cameras");
    press(&mut app, "camera.next");
    assert_eq!(app.camera(), (1, 2));
    assert_eq!(cameras.open.get(), (1, 2), "one left, two for a moment");
    // the picture of the first does not stay on show, and nothing is taken of it
    press(&mut app, "camera.shoot");
    assert_eq!(app.notice(), &Notice::Ready);
    // the second refuses: this one goes on, and the window says so
    cameras.refuse.set(Some(Fault::Busy));
    press(&mut app, "camera.next");
    assert_eq!((app.camera(), app.fault()), ((1, 2), None));
    assert_eq!(app.notice(), &Notice::NoSwitch);
    press(&mut app, "camera.next");
    assert_eq!(app.camera(), (0, 2), "round again");
    // not in the middle of a film
    choose(&mut app, "camera.mode", 1);
    show(&mut app, &cameras.lens(0), middle(640, 480));
    let next = find(&mut app, "camera.next").unwrap();
    assert!(!app.ui.is_disabled(next));
    assert_eq!(*cameras.opened.borrow(), [0, 1, 0, 0]);
}

#[test]
fn the_button_comes_with_a_second_camera_and_the_first_takes_over_when_it_leaves() {
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::default());
    show(&mut app, &cameras.lens(0), middle(640, 480));
    assert!(find(&mut app, "camera.next").is_none(), "one camera");
    // a webcam is plugged in while the window is open
    cameras.all.borrow_mut().push(Lens::default());
    app.poll(Instant::now()).unwrap();
    press(&mut app, "camera.next");
    assert_eq!(app.camera(), (1, 2));
    // and unplugged: its stream ends, the first goes on without a word from the person
    let gone = cameras.all.borrow_mut().pop().unwrap();
    gone.end.set(Some(Fault::Missing));
    app.poll(Instant::now()).unwrap();
    assert_eq!((app.camera().0, app.fault()), (0, None));
    app.poll(Instant::now()).unwrap();
    assert!(find(&mut app, "camera.next").is_none());
    // the only one left is unplugged: the window says why
    cameras.lens(0).end.set(Some(Fault::Missing));
    app.poll(Instant::now()).unwrap();
    assert_eq!(app.fault(), Some(Fault::Missing));
}

/// Before, the window looked at the pointer alone: with a finger the corners of a sheet could
/// not be moved and the last picture did not open.
#[test]
fn a_finger_drags_a_corner_and_two_change_the_zoom() {
    let cameras = Cameras::new(1);
    let mut app = window(&cameras, Places::default(), Lang::De, PHONE);
    choose(&mut app, "camera.mode", 2);
    let lens = cameras.lens(0);
    show(&mut app, &lens, middle(640, 480));
    let found = app.sheet().expect("the sheet is found");
    let area = find(&mut app, "camera.picture").unwrap();
    app.ui.layout();
    let rect = app.ui.rect(area).unwrap();
    let fit = ultar_camera::frame::fit((640, 480), (rect.w as u32, rect.h as u32));
    let place = |p: (f32, f32)| {
        let (x, y) = (p.0 * fit.w as f32 / 640.0, p.1 * fit.h as f32 / 480.0);
        Point::new(rect.x + fit.x as f32 + x, rect.y + fit.y as f32 + y)
    };
    let pos = place(found.0[0]);
    app.touch(Event::TouchDown { id: 1, pos }).unwrap();
    let pos = place((60.0, 40.0));
    app.touch(Event::TouchMove { id: 1, pos }).unwrap();
    app.touch(Event::TouchUp { id: 1, pos }).unwrap();
    let moved = app.sheet().unwrap().0[0];
    assert!((moved.0 - 60.0).abs() < 4.0 && (moved.1 - 40.0).abs() < 4.0);
    assert!(find(&mut app, "camera.auto").is_some());
    let (a, b) = (place((300.0, 200.0)), place((340.0, 200.0)));
    app.touch(Event::TouchDown { id: 1, pos: a }).unwrap();
    app.touch(Event::TouchDown { id: 2, pos: b }).unwrap();
    let pos = Point::new(b.x + 60.0, b.y);
    app.touch(Event::TouchMove { id: 2, pos }).unwrap();
    assert_eq!(app.zoom(), Zoom::Two);
}

/// Every control of every tab lies inside the window and none on another, in each language, on a
/// phone upright and sideways, in a small window and on a desktop; the round button is in the
/// middle.
#[test]
fn everything_fits_a_phone_a_small_window_and_a_desktop() {
    let dir = root("sizes");
    std::fs::create_dir_all(dir.join("media-pictures/Kamera")).unwrap();
    let shot = dir.join("media-pictures/Kamera/Foto_2026-12-01_14-03-09.jpg");
    std::fs::write(shot, middle(640, 480)).unwrap();
    let (small, wide) = (Size::new(640.0, 480.0), Size::new(1440.0, 860.0));
    for size in [PHONE, SIDEWAYS, small, DESK, wide] {
        for lang in [Lang::De, Lang::En, Lang::Ar] {
            if size == wide && lang != Lang::De {
                continue;
            }
            for mode in 0..4 {
                let cameras = Cameras::new(2);
                let mut app = window(&cameras, Places::in_areas(&dir), lang, size);
                choose(&mut app, "camera.mode", mode);
                let lens = cameras.lens(0);
                let picture = match mode {
                    3 => qr("https://ultar.code-craft.tech/hilfe"),
                    _ => middle(640, 480),
                };
                show(&mut app, &lens, picture);
                if mode == 2 {
                    press(&mut app, "camera.scan");
                }
                let name = format!("{}-{}x{}-{mode}", lang.code(), size.w, size.h);
                dump(&mut app, &format!("form-{name}"));
                fits(&mut app, size, &name);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn fits(app: &mut CameraApp, size: Size, name: &str) {
    app.ui.layout();
    let keys = [
        "camera.mode",
        "camera.picture",
        "camera.zoom",
        "camera.timer",
        "camera.tone",
        "camera.last",
        "camera.gallery",
        "camera.next",
        "camera.shoot",
        "camera.record",
        "camera.scan",
        "camera.discard",
        "camera.finish",
        "camera.copy",
        "camera.open",
    ];
    let mut seen = Vec::new();
    for key in keys {
        let Some(node) = find(app, key) else { continue };
        let r = app.ui.rect(node).unwrap();
        let inside = r.x >= 0.0 && r.y >= 0.0 && r.right() <= size.w && r.bottom() <= size.h;
        assert!(inside, "{name}: {key} {r:?}");
        for (other, o) in &seen {
            let o: &ultar_ui::Rect = o;
            let apart = r.right() <= o.x || o.right() <= r.x || r.bottom() <= o.y;
            assert!(apart || o.bottom() <= r.y, "{name}: {key} on {other}");
        }
        seen.push((key, r));
        if key == "camera.picture" {
            assert!(r.h >= 140.0 && r.w >= 200.0, "{name}: {r:?}");
        }
        let round = ["camera.shoot", "camera.record", "camera.scan"].contains(&key);
        if round && size.h > size.w.min(480.0) {
            let off = r.center().x - size.w / 2.0;
            assert!(off.abs() < 1.0, "{name}: {off} beside the middle");
            assert!((r.w, r.h) == (64.0, 64.0), "{name}: {r:?}");
        }
    }
    assert!(seen.len() >= 5, "{name}: {}", seen.len());
}

/// The window is built anew after most actions: the control that was used has the keyboard still.
/// Before, the next key went nowhere.
#[test]
fn the_control_in_use_keeps_the_keyboard() {
    let cameras = Cameras::new(2);
    let mut app = desk(&cameras, Places::default());
    show(&mut app, &cameras.lens(0), middle(640, 480));
    let zoom = find(&mut app, "camera.zoom").unwrap();
    app.ui.focus(zoom).unwrap();
    choose(&mut app, "camera.zoom", 2);
    assert_eq!(app.ui.focused(), find(&mut app, "camera.zoom"));
    let mode = find(&mut app, "camera.mode").unwrap();
    app.ui.focus(mode).unwrap();
    choose(&mut app, "camera.mode", 1);
    assert_eq!(app.ui.focused(), find(&mut app, "camera.mode"));
}

/// A click on the last picture with a finger opens the gallery.
#[test]
fn a_finger_opens_the_last_picture() {
    let dir = root("finger");
    let cameras = Cameras::new(1);
    let mut app = window(&cameras, Places::in_areas(&dir), Lang::En, PHONE);
    show(&mut app, &cameras.lens(0), middle(640, 480));
    press(&mut app, "camera.shoot");
    let last = find(&mut app, "camera.last").expect("the last picture");
    app.ui.layout();
    let pos = app.ui.rect(last).unwrap().center();
    app.touch(Event::TouchDown { id: 9, pos }).unwrap();
    assert!(!app.gallery_open());
    app.touch(Event::TouchUp { id: 9, pos }).unwrap();
    assert!(app.gallery_open());
    let button = PointerButton::Primary;
    app.pointer(Event::PointerUp { pos, button }).unwrap();
    assert!(named(&mut app, &Label::key("camera.gallery.back")).is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
