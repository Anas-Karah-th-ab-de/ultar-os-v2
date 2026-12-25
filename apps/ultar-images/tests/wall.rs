//! "As background" (OFFEN-PLAN 9.12) against a stand-in for the desktop: the picture as it is
//! shown, in the size the desktop names; without a desktop there is no such command.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use ultar_i18n::Lang;
use ultar_images::app::Command;
use ultar_images::app_wall::WallPort;
use ultar_ui::event::Key;

/// The size of a picture and its pixels.
type Given = ((u32, u32), Vec<u8>);

/// A desktop of `room` that remembers what it was given and answers `takes`.
struct Desktop {
    room: Option<(u32, u32)>,
    takes: bool,
    given: Mutex<Vec<Given>>,
}

impl WallPort for Desktop {
    fn room(&self) -> Option<(u32, u32)> {
        self.room
    }

    fn set(&self, size: (u32, u32), rgb: &[u8]) -> bool {
        self.given.lock().unwrap().push((size, rgb.to_vec()));
        self.takes
    }
}

fn desktop(room: Option<(u32, u32)>, takes: bool) -> Arc<Desktop> {
    let given = Mutex::default();
    Arc::new(Desktop { room, takes, given })
}

#[test]
fn the_picture_as_it_is_shown_becomes_the_background() {
    let root = trip();
    // upright: red above, blue below
    let halves = image::RgbImage::from_fn(100, 200, |_, y| {
        image::Rgb(if y < 100 { [200, 0, 0] } else { [0, 0, 200] })
    });
    halves.save(root.0.join(format!("{TRIP}/b.png"))).unwrap();
    let mut app = window(&root, Some(B), Lang::De, WIDE);
    let d = desktop(Some((80, 45)), true);
    app.set_desktop(Some(d.clone()));
    assert!(app.poll().unwrap());
    assert!(app.more().contains(&Command::Background));
    click(&mut app, Command::More);
    shot(&mut app, "images-mehr-de");
    key(&mut app, Key::Escape);
    // turned a quarter clockwise: blue on the one side, red on the other
    key(&mut app, Key::Char('r'));
    app.command(Command::Background).unwrap();
    until(&mut app, "handed over", |app| !app.setting_background());
    let given = d.given.lock().unwrap();
    let (size, rgb) = &given[0];
    assert_eq!((*size, rgb.len()), ((80, 45), 80 * 45 * 3));
    let at = |x: usize, y: usize| &rgb[(y * 80 + x) * 3..][..3];
    assert_eq!(
        (at(5, 20), at(75, 20)),
        (&[0, 0, 200][..], &[200, 0, 0][..])
    );
    assert_eq!(app.ui.toasts().len(), 1);
    shot(&mut app, "images-hintergrund-de");
    assert!(app.may_close().unwrap(), "nothing of it needs saving");
}

#[test]
fn without_a_desktop_there_is_no_such_command_and_a_refusal_is_said() {
    let root = trip();
    let mut app = window(&root, Some(B), Lang::En, WIDE);
    assert!(!app.more().contains(&Command::Background));
    app.set_desktop(Some(desktop(None, true)));
    app.poll().unwrap();
    assert!(!app.more().contains(&Command::Background), "a phone");
    let d = desktop(Some((8, 8)), false);
    app.set_desktop(Some(d.clone()));
    app.poll().unwrap();
    app.command(Command::Background).unwrap();
    until(&mut app, "refused", |app| !app.setting_background());
    assert_eq!(
        (d.given.lock().unwrap().len(), app.ui.toasts().len()),
        (1, 1)
    );
    assert!(app.enabled(Command::Background), "it can be tried again");
}
