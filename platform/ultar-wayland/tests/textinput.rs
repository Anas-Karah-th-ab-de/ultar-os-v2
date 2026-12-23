//! Text fields of a Wayland app: the compositor's on-screen keyboard hears of them and its text
//! reaches the app; nothing arrives without a field.

mod common;

use common::app::{op, App};
use common::native::Peer;
use common::wl::{Arg, Args};
use common::{alt_tab, mapped, Harness};
use std::time::Duration;
use ultar_surface::proto::{Event, ImeKey, Request, Rights, Role};

const BLUE: u32 = 0xFF33_66CC;
const T: Duration = Duration::from_secs(5);

// zwp_text_input_manager_v3, zwp_text_input_v3: requests
const GET_TEXT_INPUT: u16 = 1;
const ENABLE: u16 = 1;
const DISABLE: u16 = 2;
const CONTENT_TYPE: u16 = 5;
const COMMIT: u16 = 7;
// events
const ENTER: u16 = 0;
const LEAVE: u16 = 1;
const COMMIT_STRING: u16 = 3;
const DONE: u16 = 5;
/// `content_purpose.email`, and `ultar-ime`'s number for it.
const EMAIL: (u32, u8) = (6, 6);
/// `content_hint.hidden_text`; a password for `ultar-ime`.
const HIDDEN: (u32, u8) = (0x40, 2);

/// The newest state the on-screen keyboard was told.
fn told(h: &mut Harness, osk: &mut Peer) -> Option<(bool, u8)> {
    osk.pump(&mut h.comp);
    osk.events.iter().rev().find_map(|e| match e {
        Event::ImeState { active, purpose } => Some((*active, *purpose)),
        _ => None,
    })
}

#[test]
fn the_on_screen_keyboard_types_into_the_field_of_the_app() {
    let mut h = Harness::start_rights("text", &["sleep", "30"], Rights::INPUT_METHOD);
    let mut app = App::connect(&mut h);
    app.input();
    // the registry is object 2
    let manager = app.bind(2, "zwp_text_input_manager_v3", 1);
    let input = app.wl.new_id();
    let args = [Arg::U(input), Arg::U(app.seat)];
    app.wl.send(manager, GET_TEXT_INPUT, &args);
    let win = app.window(&mut h, "Text", (500, 360), BLUE);
    mapped(&mut h, &mut app, BLUE, 500 * 360 * 9 / 10);
    assert!(app.until(&mut h, T, |w| w.has(input, ENTER)));
    let entered = app.wl.take(input, ENTER);
    assert_eq!(Args::of(&entered[0]).u(), win.surface);

    let mut osk = Peer::connect(&mut h.comp);
    assert_ne!(told(&mut h, &mut osk).map(|t| t.0), Some(true));
    app.wl.send(input, ENABLE, &[]);
    let kind = [Arg::U(0), Arg::U(EMAIL.0)];
    app.wl.send(input, CONTENT_TYPE, &kind);
    assert!(app.roundtrip(&mut h));
    assert_ne!(
        told(&mut h, &mut osk).map(|t| t.0),
        Some(true),
        "before commit"
    );
    app.wl.send(input, COMMIT, &[]);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut osk), Some((true, EMAIL.1)));

    // its panel, then text and a key
    osk.surface(&mut h.comp, Role::InputPanel, (1280, 200), 0x33_3333);
    let typed = "مرحبا";
    osk.send(&Request::ImeCommit { text: typed.into() });
    osk.send(&Request::ImeKey { key: ImeKey::Enter });
    osk.pump(&mut h.comp);
    assert!(app.until(&mut h, T, |w| w.has(input, DONE)));
    let text = app.wl.take(input, COMMIT_STRING);
    assert_eq!(Args::of(&text[0]).s(), typed);
    let done = app.wl.take(input, DONE);
    assert_eq!(Args::of(&done[0]).u(), 1, "the app's commits");
    let keyboard = app.keyboard;
    assert!(
        app.until(&mut h, T, |w| w.has(keyboard, 3)),
        "Enter is a key"
    );

    // a hidden field is a password, whatever purpose it names
    let kind = [Arg::U(HIDDEN.0), Arg::U(EMAIL.0)];
    app.wl.send(input, CONTENT_TYPE, &kind);
    app.wl.send(input, COMMIT, &[]);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut osk), Some((true, HIDDEN.1)));

    without_a_field_text_goes_nowhere(&mut h, &mut app, &mut osk, input);
}

/// No field: the keyboard goes, and text of it goes nowhere.
fn without_a_field_text_goes_nowhere(h: &mut Harness, app: &mut App, osk: &mut Peer, input: u32) {
    app.wl.send(input, DISABLE, &[]);
    app.wl.send(input, COMMIT, &[]);
    assert!(app.roundtrip(h));
    assert_eq!(told(h, osk).map(|t| t.0), Some(false));
    osk.send(&Request::ImeCommit { text: "x".into() });
    osk.pump(&mut h.comp);
    assert!(app.roundtrip(h));
    assert!(!app.wl.has(input, COMMIT_STRING));
    assert!(app.wl.error().is_none());
}

#[test]
fn a_field_ends_with_the_keyboard_focus() {
    let mut h = Harness::start_rights("textoff", &["sleep", "30"], Rights::INPUT_METHOD);
    let mut app = App::connect(&mut h);
    app.input();
    let manager = app.bind(2, "zwp_text_input_manager_v3", 1);
    let input = app.wl.new_id();
    let args = [Arg::U(input), Arg::U(app.seat)];
    app.wl.send(manager, GET_TEXT_INPUT, &args);
    let win = app.window(&mut h, "Text", (500, 360), BLUE);
    mapped(&mut h, &mut app, BLUE, 500 * 360 * 9 / 10);
    // it hears of changes from now on
    let mut other = Peer::connect(&mut h.comp);
    other.pump(&mut h.comp);
    app.wl.send(input, ENABLE, &[]);
    app.wl.send(input, COMMIT, &[]);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut other), Some((true, 0)));
    other.window(&mut h.comp, (120, 80), 0xFF22_AA44);
    alt_tab(&mut h);
    assert!(app.until(&mut h, T, |w| w.has(input, LEAVE)));
    assert_eq!(told(&mut h, &mut other).map(|t| t.0), Some(false));
    // back: the app has to say it again
    alt_tab(&mut h);
    app.wl.take(input, ENTER);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut other).map(|t| t.0), Some(false));
    // the window goes with its field on: the bridge names no surface that is gone
    app.wl.send(input, ENABLE, &[]);
    app.wl.send(input, COMMIT, &[]);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut other), Some((true, 0)));
    app.wl.send(win.top, op::DESTROY, &[]);
    app.wl.send(win.xdg, op::DESTROY, &[]);
    app.wl.send(win.surface, op::DESTROY, &[]);
    assert!(app.roundtrip(&mut h));
    assert_eq!(told(&mut h, &mut other).map(|t| t.0), Some(false));
    assert!(h.alive() && app.wl.error().is_none());
}
