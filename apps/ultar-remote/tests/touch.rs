//! Fingers on the picture, as on a tablet without mouse and keyboard: what reaches the other
//! device, and the button for the on-screen keyboard.

mod common;

use common::*;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh_view::{Button, RemoteInput};
use ultar_i18n::Lang;
use ultar_remote::app::{RemoteApp, LONG_PRESS};
use ultar_remote::port::FakePort;
use ultar_surface::proto::{Event as Wire, SurfaceId, FIXED_ONE};
use ultar_surface::ui::Contacts;
use ultar_ui::event::Event;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::{audit, Point, Size};

const SURFACE: SurfaceId = SurfaceId(1);

thread_local! {
    /// What the window knows of the fingers (one test, one thread).
    static WINDOW: RefCell<Contacts> = RefCell::default();
}

/// A touch as the compositor says it; the window brings it to the widget tree and to the app.
fn touch(app: &mut RemoteApp, event: &Wire, now: Instant) {
    let event = WINDOW.with_borrow_mut(|w| w.translate(event)).unwrap();
    let actions = app.ui.handle(event).actions;
    app.actions(actions, now).unwrap();
    app.touch(event, now).unwrap();
}

fn fixed(v: f32) -> i32 {
    (v * FIXED_ONE as f32).round() as i32
}

fn down(app: &mut RemoteApp, id: u32, pos: Point, now: Instant) {
    let event = Wire::TouchDown {
        surface: SURFACE,
        id,
        x: fixed(pos.x),
        y: fixed(pos.y),
        serial: 1,
    };
    touch(app, &event, now);
}

fn moves(app: &mut RemoteApp, id: u32, pos: Point, now: Instant) {
    let event = Wire::TouchMove {
        surface: SURFACE,
        id,
        x: fixed(pos.x),
        y: fixed(pos.y),
    };
    touch(app, &event, now);
}

fn up(app: &mut RemoteApp, id: u32, now: Instant) {
    let event = Wire::TouchUp {
        surface: SURFACE,
        id,
    };
    touch(app, &event, now);
}

fn sent(port: &FakePort) -> Vec<RemoteInput> {
    std::mem::take(&mut port.0.borrow_mut().inputs)
}

fn button(x: u32, y: u32, button: Button, down: bool) -> RemoteInput {
    RemoteInput::Button { x, y, button, down }
}

fn session() -> (RemoteApp, FakePort, Instant) {
    let (mut app, port) = fresh();
    let now = Instant::now();
    running(&mut app, &port, now);
    (app, port, now)
}

#[test]
fn a_tap_is_a_click_and_a_moving_finger_drags() {
    let (mut app, port, now) = session();
    let p = at(&mut app, 40, 50);
    down(&mut app, 1, p, now);
    assert_eq!(sent(&port), [], "it may still become something else");
    up(&mut app, 1, now);
    let left = |x, y, down| button(x, y, Button::Left, down);
    assert_eq!(sent(&port), [left(40, 50, true), left(40, 50, false)]);

    let (from, to) = (at(&mut app, 40, 50), at(&mut app, 140, 90));
    down(&mut app, 1, from, now);
    moves(
        &mut app,
        1,
        Point {
            x: from.x + 3.0,
            ..from
        },
        now,
    );
    assert_eq!(sent(&port), [], "a finger is never quite still");
    moves(&mut app, 1, to, now);
    up(&mut app, 1, now);
    let to = RemoteInput::Move { x: 140, y: 90 };
    let drag = [left(40, 50, true), to, left(140, 90, false)];
    assert_eq!(sent(&port), drag);
}

#[test]
fn a_long_press_is_the_right_button_once() {
    let (mut app, port, now) = session();
    let p = at(&mut app, 60, 70);
    down(&mut app, 1, p, now);
    let later = now + LONG_PRESS;
    app.poll(later - Duration::from_millis(1)).unwrap();
    assert_eq!(sent(&port), []);
    app.poll(later).unwrap();
    app.poll(later + LONG_PRESS).unwrap();
    up(&mut app, 1, later);
    let right = |down| button(60, 70, Button::Right, down);
    assert_eq!(sent(&port), [right(true), right(false)]);
}

#[test]
fn two_fingers_turn_the_wheel_and_press_nothing() {
    let (mut app, port, now) = session();
    let (a, b) = (at(&mut app, 100, 120), at(&mut app, 130, 120));
    down(&mut app, 1, a, now);
    down(&mut app, 2, b, now);
    for step in 1..=3 {
        let y = a.y - 40.0 * step as f32;
        moves(&mut app, 1, Point { x: a.x, y }, now);
    }
    app.poll(now + 2 * LONG_PRESS).unwrap();
    up(&mut app, 2, now);
    up(&mut app, 1, now);
    let mut lines = 0;
    for input in sent(&port) {
        let RemoteInput::Wheel {
            x: 100,
            y: 120,
            lines: l,
        } = input
        else {
            panic!("{input:?}");
        };
        lines += l;
    }
    assert_eq!(lines, 2, "120 points up: two notches of 48 further down");
}

/// A touch that ends otherwise (the compositor took it for a gesture) holds nothing back and
/// clicks nothing.
#[test]
fn a_cancelled_touch_lets_go() {
    let (mut app, port, now) = session();
    let (from, to) = (at(&mut app, 40, 50), at(&mut app, 140, 90));
    let cancel = Wire::TouchCancel { surface: SURFACE };
    down(&mut app, 1, from, now);
    touch(&mut app, &cancel, now);
    assert_eq!(sent(&port), []);
    down(&mut app, 1, from, now);
    moves(&mut app, 1, to, now);
    touch(&mut app, &cancel, now);
    let last = button(140, 90, Button::Left, false);
    assert_eq!(sent(&port).last(), Some(&last));
}

/// The button for the on-screen keyboard comes with the first touch of the picture, never with
/// the mouse, and a finger on the toolbar presses only the toolbar.
#[test]
fn the_on_screen_keyboard_has_a_button_for_fingers() {
    let (mut app, port, now) = session();
    let p = at(&mut app, 40, 50);
    does(&mut app, Event::PointerMove { pos: p });
    assert!(!has(&mut app, "remote.keyboard"), "a mouse is no finger");
    down(&mut app, 1, p, now);
    up(&mut app, 1, now);
    assert!(has(&mut app, "remote.keyboard") && !app.typing());
    sent(&port);
    let tap = |app: &mut RemoteApp, key: &str| {
        let id = find(app, key);
        let pos = app.ui.rect(id).unwrap().center();
        down(app, 1, pos, now);
        up(app, 1, now);
    };
    tap(&mut app, "remote.keyboard");
    assert!(app.typing());
    tap(&mut app, "remote.keyboard.hide");
    assert!(!app.typing());
    tap(&mut app, "remote.keyboard");
    assert_eq!(sent(&port), [], "nothing of it for the other device");
    tap(&mut app, "remote.stop");
    assert!(!app.typing(), "it goes with the session");
}

/// The toolbar with all its buttons fits a tablet held upright, in every language.
#[test]
fn the_toolbar_fits_an_upright_tablet() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let (mut app, port) = app_in(lang, ThemeKind::Dark);
        let now = Instant::now();
        app.ui.set_size(Size::new(768.0, 1024.0)).unwrap();
        app.rebuild().unwrap();
        running(&mut app, &port, now);
        let p = at(&mut app, 40, 50);
        down(&mut app, 1, p, now);
        up(&mut app, 1, now);
        let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui).unwrap());
        let problems = audit::problems(&drawn);
        assert!(problems.is_empty(), "{lang:?}: {problems:?}");
        for key in ["keys", "quality", "keyboard", "stop"] {
            let id = find(&mut app, &format!("remote.{key}"));
            let r = app.ui.rect(id).unwrap();
            assert!(r.x >= 0.0 && r.right() <= 768.0, "{lang:?}: {key} {r:?}");
        }
    }
}
