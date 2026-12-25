//! Codes in the camera window (OFFEN-PLAN 9.11): a web address opens after a question that names
//! the site, a Wi-Fi network goes to Settings, a bar code is read and copied – and reading alone
//! does nothing.
#![allow(clippy::unwrap_used)]

mod common;
#[path = "../../../platform/ultar-codes/tests/drawing/mod.rs"]
mod drawing;

use common::*;
use std::time::Instant;
use ultar_bus::messages::net::NetCode;
use ultar_camera::app::{CameraApp, Notice, Wish};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers};
use ultar_ui::widgets::Label;
use ultar_ui::Size;

const PHONE: Size = Size { w: 360.0, h: 760.0 };

/// The code tab of a window on `size`, with a code saying `text` in the picture.
fn reads(text: &str, lang: Lang, size: Size) -> (CameraApp, Lens) {
    let cameras = Cameras::new(1);
    let mut app = window(&cameras, Places::default(), lang, size);
    choose(&mut app, "camera.mode", 3);
    let lens = cameras.lens(0);
    show(&mut app, &lens, qr(text));
    assert_eq!(app.code().expect("the code is read").text, text);
    assert_eq!(app.take_wish(), None, "reading a code does nothing");
    (app, lens)
}

/// A key as the window gets it: the tree first, then the app.
fn typed(app: &mut CameraApp, key: Key) {
    let modifiers = Modifiers::NONE;
    let event = Event::Key { key, modifiers };
    let actions = app.ui.handle(event).actions;
    app.actions(actions, WALL, Instant::now()).unwrap();
}

#[test]
fn a_web_address_opens_after_the_persons_yes() {
    let text = "https://ultar.code-craft.tech/hilfe?x=1";
    let (mut app, _) = reads(text, Lang::En, DESK);
    assert!(named(&mut app, &Label::data(text)).is_some(), "it is shown");
    press(&mut app, "camera.open");
    assert_eq!(app.take_wish(), None, "first the question");
    let host = Label::data("ultar.code-craft.tech");
    assert!(named(&mut app, &host).is_some(), "the site by its name");
    let cancel = find(&mut app, "camera.open.no");
    assert_eq!(app.ui.focused(), cancel, "Enter does not open it");
    dump(&mut app, "code-web");
    press(&mut app, "camera.open.yes");
    assert_eq!(app.take_wish(), Some(Wish::Web(text.into())));
    let said = Notice::Opening("ultar.code-craft.tech".into());
    assert_eq!(app.notice(), &said);
    assert!(find(&mut app, "camera.open.yes").is_none(), "closed");
    // the launcher found no browser: the window says so
    app.not_opened().unwrap();
    assert_eq!(app.notice(), &Notice::NotOpened);
}

#[test]
fn no_and_escape_open_nothing() {
    for escape in [false, true] {
        let (mut app, _) = reads("https://example.org/", Lang::En, DESK);
        press(&mut app, "camera.open");
        // the keyboard is on "Cancel"
        typed(&mut app, if escape { Key::Escape } else { Key::Enter });
        assert_eq!(app.take_wish(), None);
        assert!(find(&mut app, "camera.open.no").is_none(), "closed");
        assert!(find(&mut app, "camera.open").is_some(), "the code stays");
    }
}

/// The question is about one address: another code in the picture does not slip under it.
#[test]
fn another_code_waits_while_the_question_is_open() {
    let (mut app, lens) = reads("https://good.example/", Lang::En, DESK);
    press(&mut app, "camera.open");
    for _ in 0..8 {
        show(&mut app, &lens, qr("https://evil.example/"));
    }
    press(&mut app, "camera.open.yes");
    let wanted = Wish::Web("https://good.example/".into());
    assert_eq!(app.take_wish(), Some(wanted));
}

#[test]
fn an_address_that_can_deceive_is_named_as_such() {
    for (text, host, key) in [
        ("http://example.org/", "example.org", "camera.open.plain"),
        (
            "https://bank.example@evil.example/",
            "evil.example",
            "camera.open.masked",
        ),
        (
            "https://xn--pypal-4ve.com/",
            "xn--pypal-4ve.com",
            "camera.open.letters",
        ),
    ] {
        let (mut app, _) = reads(text, Lang::En, DESK);
        press(&mut app, "camera.open");
        assert!(named(&mut app, &Label::data(host)).is_some(), "{host}");
        assert!(find(&mut app, key).is_some(), "{key}");
    }
    let (mut app, _) = reads("https://example.org/", Lang::En, DESK);
    press(&mut app, "camera.open");
    for key in ["plain", "masked", "letters"] {
        let key = format!("camera.open.{key}");
        assert!(find(&mut app, &key).is_none(), "nothing to warn of");
    }
}

#[test]
fn a_network_goes_to_settings_and_its_password_nowhere_else() {
    let text = "WIFI:T:WPA;S:KM Gast;P:correct horse;;";
    let (mut app, _) = reads(text, Lang::En, DESK);
    let found = Label::key_with("camera.net.found", &[("name", "KM Gast")]);
    assert!(named(&mut app, &found).is_some(), "named");
    let words = format!("{:?}", app.ui.a11y_tree());
    assert!(!words.contains("correct horse"), "never on the screen");
    assert!(find(&mut app, "camera.copy").is_none(), "nor copied");
    dump(&mut app, "code-wifi");
    press(&mut app, "camera.net.join");
    let Some(Wish::Open { app: opener, uri }) = app.take_wish() else {
        panic!("no wish");
    };
    assert_eq!(opener, "settings");
    assert_eq!(NetCode::from_link(&uri), NetCode::from_code(text));
    assert_eq!(app.notice(), &Notice::Joining("KM Gast".into()));
    // one this device cannot join with a code: said, and nothing is offered
    let (mut app, _) = reads("WIFI:T:WEP;S:old;P:abcde;;", Lang::En, DESK);
    let why = Label::key_with("camera.net.unsupported", &[("name", "old")]);
    assert!(named(&mut app, &why).is_some());
    assert!(find(&mut app, "camera.net.join").is_none());
}

#[test]
fn a_bar_code_is_read_and_copied() {
    let cameras = Cameras::new(1);
    let mut app = desk(&cameras, Places::default());
    choose(&mut app, "camera.mode", 3);
    let samples = drawing::samples();
    let (_, text, pattern) = samples
        .iter()
        .find(|(kind, _, _)| *kind == ultar_camera::code::Kind::Ean13)
        .expect("a sample");
    let shot = drawing::PLAIN;
    let gray = drawing::shot(pattern, shot);
    let picture = grey(&gray, shot.w as u32, shot.h as u32);
    show(&mut app, &cameras.lens(0), picture);
    let args = [("kind", "EAN-13"), ("text", text.as_str())];
    let found = Label::key_with("camera.bar.found", &args);
    assert!(named(&mut app, &found).is_some(), "{:?}", app.code());
    dump(&mut app, "code-bar");
    assert!(find(&mut app, "camera.open").is_none());
    press(&mut app, "camera.copy");
    assert_eq!(app.take_wish(), Some(Wish::Copy(text.clone())));
    assert_eq!(app.notice(), &Notice::Copied);
}

/// The pictures for the boards: a phone, dark, Arabic.
#[test]
fn on_a_phone_the_question_stands_at_the_bottom() {
    let text = "http://ultar.code-craft.tech/hilfe";
    let (mut app, _) = reads(text, Lang::Ar, PHONE);
    dump(&mut app, "code-phone");
    press(&mut app, "camera.open");
    dump(&mut app, "code-web-phone");
    let yes = find(&mut app, "camera.open.yes").unwrap();
    app.ui.layout();
    let place = app.ui.rect(yes).unwrap();
    assert!(place.y > PHONE.h / 2.0 && place.h >= 44.0, "{place:?}");
    // a press beside the sheet closes it, nothing opens
    let button = ultar_ui::event::PointerButton::Primary;
    let pos = ultar_ui::Point::new(20.0, 20.0);
    for event in [
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ] {
        let actions = app.ui.handle(event).actions;
        app.actions(actions, WALL, Instant::now()).unwrap();
    }
    assert!(find(&mut app, "camera.open.yes").is_none());
    assert_eq!(app.take_wish(), None);
    assert!(matches!(app.notice(), Notice::Ready));
    act(&mut app, "camera.copy", ActionKind::Activated);
    assert_eq!(app.take_wish(), Some(Wish::Copy(text.into())));
}
