//! Pictures the person chooses, and the drawings that ask for endless work (OFFEN-PLAN 9.12):
//! a handed-over picture finds its folder; the helper paints a drawing, and is gone at once
//! when the person goes on or the time is over.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::drawing::{Painter, FLAG};
use ultar_images::place::ReadError;
use ultar_ui::event::{Event, Key, PointerButton};

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="32">"#;

/// A drawing that would paint for minutes: blurs over the whole canvas, one after the other.
fn endless() -> String {
    let blur = r#"<feGaussianBlur stdDeviation="9"/>"#.repeat(40);
    let filter = format!(r#"<filter id="f" x="-9" y="-9" width="99" height="99">{blur}</filter>"#);
    let one = r##"<g filter="url(#f)"><rect width="64" height="32" fill="red"/></g>"##;
    format!("{HEAD}{filter}{}</svg>", one.repeat(4000))
}

fn helper() -> Painter {
    Painter::apart(PathBuf::from(env!("CARGO_BIN_EXE_ultar-images")))
}

/// The helper processes started by this test process.
fn helpers() -> usize {
    let own = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").unwrap().flatten();
    let of_mine = entries.filter(|e| {
        let status = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        let parent = status.lines().find_map(|l| l.strip_prefix("PPid:"));
        let line = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        let line = String::from_utf8_lossy(&line).into_owned();
        parent.is_some_and(|p| p.trim() == own) && line.contains(FLAG)
    });
    of_mine.count()
}

fn on(root: &Root, name: &str, painter: Painter) -> ImagesApp {
    let uri = format!("files://media-pictures/{name}");
    ImagesApp::new(ui(Lang::En, WIDE), root.0.clone(), Some(&uri), painter).unwrap()
}

#[test]
fn drawings_are_painted_apart_and_endless_ones_end() {
    let root = Root::new();
    let red = format!(r#"{HEAD}<rect width="64" height="32" fill="red"/></svg>"#);
    root.write("media-pictures/a.svg", red.as_bytes());
    root.write("media-pictures/endless.svg", endless().as_bytes());
    root.write("media-pictures/bad.svg", format!("{HEAD}<rect").as_bytes());
    // the same picture as when it is painted here
    let mut app = on(&root, "a.svg", helper());
    until(&mut app, "painted", |app| app.shown() != &Shown::Loading);
    let here = window(&root, Some("files://media-pictures/a.svg"), Lang::En, WIDE);
    assert_eq!(app.shown(), here.shown());
    let mut app = on(&root, "bad.svg", helper());
    until(&mut app, "refused", |app| app.shown() != &Shown::Loading);
    assert_eq!(app.shown(), &Shown::Failed(ReadError::Damaged));
    // too much work: after a while the window says so
    let mut app = on(
        &root,
        "endless.svg",
        helper().at_most(Duration::from_secs(2)),
    );
    until(&mut app, "a helper", |_| helpers() > 0);
    until(&mut app, "given up", |app| app.shown() != &Shown::Loading);
    assert_eq!(app.shown(), &Shown::Failed(ReadError::Endless));
    until(&mut app, "the helper is gone", |_| helpers() == 0);
    // the person goes on to another picture: nobody waits, and the helper is gone
    let mut app = on(&root, "endless.svg", helper());
    until(&mut app, "a helper", |_| helpers() > 0);
    let began = Instant::now();
    app.command(Command::Prev).unwrap();
    until(&mut app, "bad.svg", |app| app.shown() != &Shown::Loading);
    until(&mut app, "the helper is gone", |_| helpers() == 0);
    assert!(began.elapsed() < Duration::from_secs(15));
    // or stops it: the button comes when it takes long, Escape does the same
    let mut app = on(&root, "endless.svg", helper());
    assert!(
        app.button(Command::Stop).is_none(),
        "no button that flickers"
    );
    until(&mut app, "stop is offered", |app| {
        app.button(Command::Stop).is_some()
    });
    shot(&mut app, "images-abbrechen-en");
    key(&mut app, Key::Escape);
    assert_eq!(app.shown(), &Shown::Failed(ReadError::Stopped));
    until(&mut app, "the helper is gone", |_| helpers() == 0);
    // closing the window ends it as well
    let mut app = on(&root, "endless.svg", helper());
    until(&mut app, "a helper", |_| helpers() > 0);
    drop(app);
    let end = Instant::now() + Duration::from_secs(15);
    while helpers() > 0 {
        assert!(Instant::now() < end, "it outlives the window");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_chosen_picture_is_shown_and_finds_the_others_of_its_folder() {
    let root = trip();
    let mut app = window(&root, None, Lang::En, WIDE);
    let file = File::open(root.0.join(format!("{TRIP}/b.png"))).unwrap();
    app.open_handed(file, "b.png").unwrap();
    assert_eq!(size_of(&app), (400, 200));
    until(&mut app, "its folder", |app| app.position().unwrap().2 == 3);
    assert_eq!(app.position(), Some(("b.png", 2, 3)));
    key(&mut app, Key::ArrowRight);
    assert_eq!(size_of(&app), (2000, 1000));
    // one from outside the places the app has: alone, and steps go nowhere
    let outside = Root::new();
    outside.picture("media-pictures/x.png", 8, 8, [1, 2, 3]);
    let file = File::open(outside.0.join("media-pictures/x.png")).unwrap();
    app.open_handed(file, "x.png").unwrap();
    for _ in 0..40 {
        app.poll().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(app.position(), Some(("x.png", 1, 1)));
    assert!(!app.enabled(Command::Next) && !app.enabled(Command::Show));
}

/// The picture is ready between the press and the release: the button does what it says.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_reading() {
    let root = Root::new();
    let red = format!(r#"{HEAD}<rect width="64" height="32" fill="red"/></svg>"#);
    root.write("media-pictures/a.svg", red.as_bytes());
    root.write("media-pictures/b.svg", red.as_bytes());
    let mut app = on(&root, "a.svg", helper());
    app.ui.layout();
    let next = app.button(Command::Next).unwrap();
    let pos = app.ui.rect(next).unwrap().center();
    let button = PointerButton::Primary;
    app.ui.handle(Event::PointerDown { pos, button });
    std::thread::sleep(Duration::from_secs(2));
    app.poll().unwrap();
    assert_eq!(app.shown(), &Shown::Loading);
    let actions = app.ui.handle(Event::PointerUp { pos, button }).actions;
    app.actions(actions).unwrap();
    assert_eq!(app.position().map(|p| p.1), Some(2));
    until(&mut app, "painted", |app| app.shown() != &Shown::Loading);
}
