//! The slide show (OFFEN-PLAN 9.12): the pictures of the folder one after the other, around the
//! end, without those that cannot be read; pause, steps, its controls and its end.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp};
use ultar_images::app_show::{ShowCommand, TIMES};
use ultar_ui::event::{ActionKind, Event, Key};
use ultar_ui::Point;

const ALL: [ShowCommand; 4] = [
    ShowCommand::Prev,
    ShowCommand::Pause,
    ShowCommand::Next,
    ShowCommand::End,
];

fn name(app: &ImagesApp) -> &str {
    app.position().unwrap().0
}

/// The moment `seconds` from now.
fn later(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}

fn started(root: &Root) -> ImagesApp {
    let mut app = window(root, Some(B), Lang::En, WIDE);
    key(&mut app, Key::F(5));
    assert!(app.showing() && app.keeps_lit() && app.show_controls());
    app
}

/// A minute for every picture: whatever the machine does meanwhile, none is due by itself.
fn calm(app: &mut ImagesApp) {
    let times = app.show_times().unwrap();
    act(app, times, ActionKind::Selected(TIMES.len() - 1));
}

#[test]
fn one_picture_follows_the_other_around_the_end() {
    let root = trip();
    // a file that is no picture lies between them
    root.write(&format!("{TRIP}/bb.png"), b"no picture at all");
    let mut app = started(&root);
    assert!(
        !app.play_show(Instant::now()).unwrap(),
        "its time is not over"
    );
    let mut seen = vec![name(&app).to_owned()];
    for round in 1..=4u64 {
        assert!(app.play_show(later(round * 60)).unwrap());
        seen.push(name(&app).to_owned());
    }
    assert_eq!(seen, ["b.png", "c.bmp", "A.jpg", "b.png", "c.bmp"]);
    // the picture fills the window, on black
    let image = shot(&mut app, "images-diaschau-bild-en");
    assert_eq!(&image.rgba[..3], [0, 0, 0]);
    let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
    assert_eq!((r.w, r.h), (WIDE.w, WIDE.h));
    // at its end the window shows that picture whole again
    key(&mut app, Key::Escape);
    assert!(!app.showing() && !app.keeps_lit());
    assert_eq!((name(&app), size_of(&app)), ("c.bmp", (2000, 1000)));
    assert!(app.button(Command::Next).is_some(), "the bar is back");
}

#[test]
fn a_pause_steps_and_another_time() {
    let root = trip();
    let mut app = started(&root);
    key(&mut app, Key::Space);
    assert!(!app.keeps_lit());
    app.play_show(later(600)).unwrap();
    assert_eq!(name(&app), "b.png");
    assert!(app.show_controls(), "a pause keeps the controls");
    // steps go on during the pause, both ways and around the start
    for (k, then) in [
        (Key::ArrowLeft, "A.jpg"),
        (Key::ArrowLeft, "c.bmp"),
        (Key::ArrowRight, "A.jpg"),
        (Key::PageDown, "b.png"),
    ] {
        key(&mut app, k);
        assert_eq!(name(&app), then);
    }
    let go_on = app.show_button(ShowCommand::Pause).unwrap();
    press(&mut app, go_on);
    assert!(app.keeps_lit());
    // a longer time: the picture stays longer
    let times = app.show_times().unwrap();
    act(&mut app, times, ActionKind::Selected(TIMES.len() - 1));
    let most = TIMES[TIMES.len() - 1];
    app.play_show(later(most - 5)).unwrap();
    assert_eq!(name(&app), "b.png");
    app.play_show(later(most + 1)).unwrap();
    assert_eq!(name(&app), "c.bmp");
    let end = app.show_button(ShowCommand::End);
    assert!(end.is_none(), "the controls went by themselves");
}

#[test]
fn the_controls_come_and_go() {
    let root = trip();
    let mut app = started(&root);
    calm(&mut app);
    assert!(app.play_show(later(4)).unwrap());
    assert!(!app.show_controls());
    assert!(app.show_button(ShowCommand::End).is_none());
    app.pointer(Event::PointerMove {
        pos: Point::new(10.0, 10.0),
    })
    .unwrap();
    assert!(app.show_controls());
    app.play_show(later(4)).unwrap();
    key(&mut app, Key::Char('x'));
    assert!(app.show_controls(), "any key brings them");
    let next = app.show_button(ShowCommand::Next).unwrap();
    app.ui.focus(next).unwrap();
    press(&mut app, next);
    assert_eq!(name(&app), "c.bmp");
    assert_eq!(
        app.ui.focused(),
        app.show_button(ShowCommand::Next),
        "the keyboard stays there"
    );
}

#[test]
fn a_finger_sweeps_to_the_next_picture_as_the_line_runs() {
    let root = trip();
    for (lang, went, then) in [
        (Lang::En, -120.0, "c.bmp"),
        (Lang::En, 120.0, "A.jpg"),
        (Lang::Ar, 120.0, "c.bmp"),
        (Lang::Ar, -120.0, "A.jpg"),
        (Lang::En, 8.0, "b.png"),
    ] {
        let mut app = window(&root, Some(B), lang, PHONE);
        key(&mut app, Key::F(5));
        calm(&mut app);
        app.play_show(later(4)).unwrap();
        let from = Point::new(180.0, 300.0);
        let to = Point::new(180.0 + went, 310.0);
        app.touch(Event::TouchDown { id: 1, pos: from }).unwrap();
        app.touch(Event::TouchUp { id: 1, pos: to }).unwrap();
        assert_eq!(name(&app), then, "{lang:?} {went}");
        // a tap brings the controls, a sweep does not
        assert_eq!(app.show_controls(), went == 8.0);
    }
}

#[test]
fn a_folder_without_a_picture_that_can_be_read_ends_the_show() {
    let root = trip();
    let mut app = started(&root);
    for gone in ["A.jpg", "b.png", "c.bmp"] {
        std::fs::remove_file(root.0.join(format!("{TRIP}/{gone}"))).unwrap();
    }
    assert!(app.play_show(later(60)).unwrap());
    assert!(!app.showing());
    assert!(!app.ui.toasts().is_empty(), "and it says why");
}

#[test]
fn one_picture_alone_is_no_show_and_the_controls_fit() {
    let root = Root::new();
    root.picture(&format!("{TRIP}/b.png"), 40, 20, [1, 2, 3]);
    let mut app = window(&root, Some(B), Lang::En, WIDE);
    key(&mut app, Key::F(5));
    assert!(!app.showing() && !app.more().contains(&Command::Show));
    let root = trip();
    for lang in [Lang::En, Lang::De, Lang::Ar] {
        for size in [WIDE, PHONE] {
            let mut app = window(&root, Some(B), lang, size);
            app.command(Command::Show).unwrap();
            let mut nodes = ALL.map(|c| app.show_button(c)).to_vec();
            nodes.push(app.show_times());
            assert_inside(&mut app, &nodes, &format!("{lang:?} {size:?}"));
            shot(
                &mut app,
                &format!("images-diaschau-{}-{}", lang.code(), size.w),
            );
        }
    }
}
