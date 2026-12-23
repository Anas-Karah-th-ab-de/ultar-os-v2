//! The picture viewer's window on a real temporary folder: opening the picture Files hands
//! over, stepping through the folder, zoom, turn, moving, the keys, what cannot be shown,
//! and that nothing outside the granted places is reachable.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::place::ReadError;
use ultar_images::view::Zoom;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Point, Size};

static N: AtomicU32 = AtomicU32::new(0);

struct Root(PathBuf);

impl Root {
    fn new() -> Root {
        let dir = std::env::temp_dir().join(format!(
            "ultar-images-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("media-pictures/رحلة")).unwrap();
        Root(dir)
    }

    fn picture(&self, rel: &str, width: u32, height: u32, colour: [u8; 3]) {
        let path = self.0.join(rel);
        image::RgbImage::from_pixel(width, height, image::Rgb(colour))
            .save(path)
            .unwrap();
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ui(lang: Lang, size: Size) -> Ui {
    Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        ultar_images::i18n::translator(lang),
    )
    .unwrap()
}

fn open(root: &Root, uri: Option<&str>, size: Size) -> ImagesApp {
    let mut app = ImagesApp::with(ui(Lang::En, size), root.0.clone(), uri, true).unwrap();
    app.ui.layout();
    app
}

fn trip() -> Root {
    let root = Root::new();
    root.picture("media-pictures/رحلة/b.png", 400, 200, [200, 30, 30]);
    root.picture("media-pictures/رحلة/A.jpg", 64, 64, [30, 200, 30]);
    root.picture("media-pictures/رحلة/c.bmp", 2000, 1000, [30, 30, 200]);
    std::fs::write(root.0.join("media-pictures/رحلة/notes.txt"), b"x").unwrap();
    std::fs::write(root.0.join("media-pictures/رحلة/.hidden.png"), b"x").unwrap();
    root
}

const B: &str = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/b.png";
const WIDE: Size = Size { w: 900.0, h: 600.0 };

fn click(app: &mut ImagesApp, command: Command) {
    let node = app.button(command).unwrap_or_else(|| panic!("{command:?}"));
    app.actions(vec![Action {
        node,
        kind: ActionKind::Activated,
    }])
    .unwrap();
    app.ui.layout();
}

fn key(app: &mut ImagesApp, key: Key) {
    app.key(Event::Key {
        key,
        modifiers: Modifiers::default(),
    })
    .unwrap();
}

fn size_of(app: &ImagesApp) -> (u32, u32) {
    match app.shown() {
        Shown::Picture(p) => (p.width, p.height),
        other => panic!("no picture: {other:?}"),
    }
}

#[test]
fn the_picture_opens_among_the_pictures_of_its_folder() {
    let root = trip();
    let mut app = open(&root, Some(B), WIDE);
    assert_eq!(size_of(&app), (400, 200));
    // sorted without regard to case; the text file and the hidden file are no pictures
    assert_eq!(app.position(), Some(("b.png", 2, 3)));
    assert!(app.enabled(Command::Prev) && app.enabled(Command::Next));
    click(&mut app, Command::Next);
    assert_eq!(app.position(), Some(("c.bmp", 3, 3)));
    assert_eq!(size_of(&app), (2000, 1000));
    assert!(!app.enabled(Command::Next));
    assert!(app.ui.is_disabled(app.button(Command::Next).unwrap()));
    click(&mut app, Command::Next);
    assert_eq!(app.position().unwrap().1, 3);
    click(&mut app, Command::Prev);
    click(&mut app, Command::Prev);
    assert_eq!(app.position(), Some(("A.jpg", 1, 3)));
    assert!(!app.enabled(Command::Prev));
    key(&mut app, Key::ArrowRight);
    key(&mut app, Key::PageDown);
    assert_eq!(app.position().unwrap().0, "c.bmp");
    key(&mut app, Key::ArrowLeft);
    assert_eq!(app.position().unwrap().0, "b.png");
}

#[test]
fn in_arabic_the_arrow_towards_the_end_of_the_line_is_next() {
    let root = trip();
    let mut app = ImagesApp::with(ui(Lang::Ar, WIDE), root.0.clone(), Some(B), true).unwrap();
    key(&mut app, Key::ArrowLeft);
    assert_eq!(app.position().unwrap().0, "c.bmp");
    key(&mut app, Key::ArrowRight);
    key(&mut app, Key::ArrowRight);
    assert_eq!(app.position().unwrap().0, "A.jpg");
}

#[test]
fn zoom_turn_and_moving() {
    let root = trip();
    let mut app = open(
        &root,
        Some("files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/c.bmp"),
        WIDE,
    );
    // larger than the window: fitted
    assert_eq!(app.view().zoom, Zoom::Fit);
    click(&mut app, Command::Actual);
    assert_eq!(app.view().zoom, Zoom::Factor(1.0));
    let before = app.view().centre;
    // dragging moves the picture under the pointer
    let inside = Point::new(450.0, 300.0);
    for event in [
        Event::PointerDown {
            pos: inside,
            button: PointerButton::Primary,
        },
        Event::PointerMove {
            pos: Point::new(350.0, 250.0),
        },
        Event::PointerUp {
            pos: Point::new(350.0, 250.0),
            button: PointerButton::Primary,
        },
    ] {
        app.pointer(event).unwrap();
    }
    let after = app.view().centre;
    assert_eq!((after.0 - before.0, after.1 - before.1), (100.0, 50.0));
    // no drag any more
    app.pointer(Event::PointerMove {
        pos: Point::new(10.0, 10.0),
    })
    .unwrap();
    assert_eq!(app.view().centre, after);
}

#[test]
fn zoom_steps_by_buttons_wheel_and_keys() {
    let root = trip();
    let mut app = open(
        &root,
        Some("files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/c.bmp"),
        WIDE,
    );
    let inside = Point::new(450.0, 300.0);
    click(&mut app, Command::Actual);
    click(&mut app, Command::ZoomIn);
    assert_eq!(app.view().zoom, Zoom::Factor(1.5));
    click(&mut app, Command::ZoomOut);
    click(&mut app, Command::ZoomOut);
    assert_eq!(app.view().zoom, Zoom::Factor(0.75));
    // the wheel zooms where the picture is, keys do the same
    app.pointer(Event::Scroll {
        pos: inside,
        lines: -1.0,
    })
    .unwrap();
    assert_eq!(app.view().zoom, Zoom::Factor(1.0));
    key(&mut app, Key::Char('-'));
    key(&mut app, Key::Char('+'));
    key(&mut app, Key::Char('r'));
    assert_eq!(app.view().turn, 1);
    click(&mut app, Command::Turn);
    assert_eq!(app.view().turn, 2);
    click(&mut app, Command::Fit);
    key(&mut app, Key::Char('1'));
    key(&mut app, Key::Char('0'));
    assert_eq!(app.view().zoom, Zoom::Fit);
    // a new picture starts fitted and upright
    click(&mut app, Command::Prev);
    assert_eq!((app.view().zoom, app.view().turn), (Zoom::Fit, 0));
}

#[test]
fn the_picture_is_painted_and_every_button_lies_in_the_window() {
    let root = trip();
    for (size, lang) in [
        (WIDE, Lang::En),
        (Size { w: 360.0, h: 640.0 }, Lang::Ar),
        (Size { w: 360.0, h: 640.0 }, Lang::De),
    ] {
        let mut app = ImagesApp::with(ui(lang, size), root.0.clone(), Some(B), true).unwrap();
        app.ui.layout();
        for command in Command::ALL {
            let node = app.button(command).unwrap_or_else(|| panic!("{command:?}"));
            let r = app.ui.rect(node).unwrap();
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && r.y + r.h <= size.h + 0.5,
                "{lang:?} {command:?} {r:?}"
            );
        }
        let img = ultar_ui::snapshot::Image::from_canvas(
            &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
        );
        // the red of the picture is on the screen
        let red = img
            .rgba
            .chunks(4)
            .filter(|p| p[0] > 180 && p[1] < 60 && p[2] < 60)
            .count();
        assert!(red > 2000, "{lang:?}: {red} red pixels");
        if let Ok(dir) = std::env::var("ULTAR_IMAGES_SHOTS") {
            let name = format!("images-{}-{}.png", lang.code(), size.w as u32);
            let png = img.encode_png().unwrap();
            ultar_ui::snapshot::write_atomic(&std::path::Path::new(&dir).join(name), &png).unwrap();
        }
    }
}

#[test]
fn what_cannot_be_shown_says_why() {
    let root = trip();
    let folder = root.0.join("media-pictures/رحلة");
    std::fs::write(folder.join("text.png"), b"just a text, not a picture").unwrap();
    let good = std::fs::read(folder.join("b.png")).unwrap();
    std::fs::write(folder.join("cut.png"), &good[..good.len() / 2]).unwrap();
    // a link to a picture outside the places, and one to a picture inside: never followed
    let outside = Root::new();
    outside.picture("media-pictures/secret.png", 8, 8, [1, 2, 3]);
    std::os::unix::fs::symlink(
        outside.0.join("media-pictures/secret.png"),
        folder.join("out.png"),
    )
    .unwrap();
    std::os::unix::fs::symlink(folder.join("b.png"), folder.join("in.png")).unwrap();
    std::os::unix::fs::symlink(outside.0.join("media-pictures"), root.0.join("linked")).unwrap();
    let base = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9";
    for (uri, why) in [
        (format!("{base}/gone.png"), ReadError::Missing),
        (format!("{base}/text.png"), ReadError::Unsupported),
        (format!("{base}/cut.png"), ReadError::Damaged),
        (format!("{base}/out.png"), ReadError::Missing),
        (format!("{base}/in.png"), ReadError::Missing),
        ("files://linked/secret.png".to_owned(), ReadError::Missing),
        (
            "files://media-pictures/../x.png".to_owned(),
            ReadError::Missing,
        ),
        ("file:///etc/passwd".to_owned(), ReadError::Missing),
    ] {
        let app = open(&root, Some(&uri), WIDE);
        assert_eq!(app.shown(), &Shown::Failed(why), "{uri}");
        for command in [Command::ZoomIn, Command::Fit, Command::Turn] {
            assert!(!app.enabled(command), "{uri}");
        }
    }
    // links are not offered while stepping either
    let app = open(&root, Some(B), WIDE);
    let (_, _, count) = app.position().unwrap();
    assert_eq!(count, 5, "A.jpg, b.png, c.bmp, cut.png, text.png");
    // nothing opened: an empty window, nothing to do
    let app = open(&root, None, WIDE);
    assert_eq!(app.shown(), &Shown::Nothing);
    assert!(Command::ALL.iter().all(|c| !app.enabled(*c)));
}

#[test]
fn a_picture_read_in_the_background_arrives() {
    let root = trip();
    let mut app = ImagesApp::new(ui(Lang::En, WIDE), root.0.clone(), Some(B)).unwrap();
    assert_eq!(app.shown(), &Shown::Loading);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while app.shown() == &Shown::Loading {
        assert!(std::time::Instant::now() < end, "the picture never arrived");
        app.poll().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(size_of(&app), (400, 200));
}

/// An animated GIF of `n` pictures of 8×4, each redder, 5 s apart, playing `repeat` times.
fn animation(n: u8, repeat: image::codecs::gif::Repeat) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = image::codecs::gif::GifEncoder::new(&mut out);
    e.set_repeat(repeat).unwrap();
    for i in 0..n {
        let px = image::RgbaImage::from_pixel(8, 4, image::Rgba([20 + i * 60, 0, 0, 255]));
        let delay = image::Delay::from_numer_denom_ms(5000, 1);
        let frame = image::Frame::from_parts(px, 0, 0, delay);
        e.encode_frame(frame).unwrap();
    }
    drop(e);
    out
}

fn redness(app: &ImagesApp) -> u8 {
    match app.shown() {
        Shown::Picture(p) => p.rgba[0],
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_animation_plays_and_stands_still_when_asked_to() {
    use image::codecs::gif::Repeat;
    use std::time::{Duration, Instant};
    let root = trip();
    let gif = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/x.gif";
    let path = root.0.join("media-pictures/رحلة/x.gif");
    std::fs::write(&path, animation(3, Repeat::Finite(2))).unwrap();
    let mut app = open(&root, Some(gif), WIDE);
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let first = redness(&app);
    assert!(!app.play(start), "its time is not over");
    let mut seen = vec![first];
    for step in 1..=20 {
        if app.play(at(step * 5200)) {
            seen.push(redness(&app));
        }
    }
    // two rounds, then the last picture stays
    assert_eq!(seen.len(), 6, "{seen:?}");
    assert!(seen[0] < seen[1] && seen[1] < seen[2]);
    assert_eq!(seen[..3], seen[3..]);
    // "less motion": the first picture only
    let mut still = ui(Lang::En, WIDE);
    still.set_reduce_motion(true);
    let mut app = ImagesApp::with(still, root.0.clone(), Some(gif), true).unwrap();
    assert!(!app.play(Instant::now() + Duration::from_secs(60)));
    assert_eq!(redness(&app), first);
}

#[test]
fn two_fingers_zoom_around_the_point_between_them_and_one_moves() {
    let root = trip();
    let c = "files://media-pictures/%D8%B1%D8%AD%D9%84%D8%A9/c.bmp";
    let mut app = open(&root, Some(c), WIDE);
    let r = app.picture_node().and_then(|n| app.ui.rect(n)).unwrap();
    let mid = Point::new(r.x + r.w / 4.0, r.y + r.h / 2.0);
    let size = (2000, 1000);
    let area = (r.w.round() as u32, r.h.round() as u32);
    let under = |app: &ImagesApp| {
        let at = (mid.x - r.x, mid.y - r.y);
        app.view().point_at(size, area, at)
    };
    let before = (app.view().scale(size, area), under(&app));
    let finger = |id: u64, dx: f32| (id, Point::new(mid.x + dx, mid.y));
    for (id, pos) in [finger(1, -40.0), finger(2, 40.0)] {
        app.touch(Event::TouchDown { id, pos }).unwrap();
    }
    for (id, pos) in [finger(1, -160.0), finger(2, 160.0)] {
        app.touch(Event::TouchMove { id, pos }).unwrap();
    }
    let after = (app.view().scale(size, area), under(&app));
    assert!(
        (after.0 / before.0 - 4.0).abs() < 0.05,
        "{before:?} {after:?}"
    );
    assert!(
        (after.1 .0 - before.1 .0).abs() < 3.0,
        "{before:?} {after:?}"
    );
    let (id, pos) = finger(2, 160.0);
    app.touch(Event::TouchUp { id, pos }).unwrap();
    // the finger left moves the picture; the zoom stays
    let centre = app.view().centre;
    let (id, pos) = finger(1, -100.0);
    app.touch(Event::TouchMove { id, pos }).unwrap();
    assert!(app.view().centre.0 < centre.0, "dragged to the right");
    assert_eq!(app.view().scale(size, area), after.0);
    assert!(app.button(Command::Fit).is_some(), "the bar is there again");
}
