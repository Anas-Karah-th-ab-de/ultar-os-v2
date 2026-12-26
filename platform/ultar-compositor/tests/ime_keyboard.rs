//! The on-screen keyboard: it hears about a focused text field before it shows its panel,
//! types text and editing keys into that field only while its panel is shown, and nothing
//! without the right `ui.input-method`.

mod common;
use common::*;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_hal::InputEventKind;
use ultar_surface::proto::{Edge, Event, ImeKey, Request, Rights, Role, SurfaceId};

fn my_uid() -> u32 {
    let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
    ultar_compositor::server::peer_of(&a).uid
}

fn config_with(rights: Rights) -> Config {
    let mut table = RightsTable::default();
    table.grant(my_uid(), rights);
    Config {
        rights: table,
        ..test_config()
    }
}

/// Creates a surface with `role` and fills it with one colour.
fn surface(p: &mut Peer, comp: &mut Compositor, (id, role): (u32, Role), size: (u32, u32)) {
    let s = SurfaceId(id);
    p.send(&Request::CreateSurface { surface: s, role });
    p.pump(comp);
    let serial = p.last_configure(s).map_or(0, |c| c.serial);
    p.fill(comp, s, serial, size, 0x333333);
}

fn ime_state(p: &Peer) -> Option<(bool, u8)> {
    p.events.iter().rev().find_map(|e| match e {
        Event::ImeState { active, purpose } => Some((*active, *purpose)),
        _ => None,
    })
}

fn keys(p: &Peer, code: u16) -> Vec<u8> {
    p.events
        .iter()
        .filter_map(|e| match e {
            Event::Key { code: c, state, .. } if *c == code => Some(*state),
            _ => None,
        })
        .collect()
}

#[test]
fn the_keyboard_follows_the_field_and_types_into_it_only_with_its_panel() {
    let mut comp = compositor(config_with(Rights::INPUT_METHOD), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    let mut osk = Peer::hello(&mut comp);
    app.send(&Request::TextInput {
        surface: s,
        enabled: true,
        purpose: 2,
    });
    app.pump(&mut comp);
    osk.pump(&mut comp);
    assert_eq!(
        ime_state(&osk),
        Some((true, 2)),
        "told before it has a panel"
    );
    // Without a panel an input method may not type (a refused request ends that client).
    let mut bare = Peer::hello(&mut comp);
    bare.send(&Request::ImeKey {
        key: ImeKey::Backspace,
    });
    bare.pump(&mut comp);
    app.pump(&mut comp);
    assert!(keys(&app, 14).is_empty());
    // With the panel shown: Backspace arrives as a press and a release, the text as text.
    surface(&mut osk, &mut comp, (2, Role::InputPanel), (800, 240));
    osk.send(&Request::ImeKey {
        key: ImeKey::Backspace,
    });
    osk.send(&Request::ImeKey { key: ImeKey::Enter });
    osk.send(&Request::ImeCommit {
        text: "مرحبا".into(),
    });
    osk.pump(&mut comp);
    app.pump(&mut comp);
    assert_eq!(keys(&app, 14), vec![1, 0]);
    assert_eq!(keys(&app, 28), vec![1, 0]);
    assert!(app
        .events
        .iter()
        .any(|e| matches!(e, Event::Text { text, .. } if text == "مرحبا")));
    // The field loses focus: the keyboard is told.
    app.send(&Request::TextInput {
        surface: s,
        enabled: false,
        purpose: 0,
    });
    app.pump(&mut comp);
    osk.pump(&mut comp);
    assert_eq!(ime_state(&osk).map(|s| s.0), Some(false));
}

#[test]
fn a_client_without_the_right_hears_nothing_and_types_nothing() {
    let mut comp = compositor(config_with(Rights::NONE), &[(800, 600)]);
    let mut app = Peer::hello(&mut comp);
    let s = app.window(&mut comp, 1, 0xff0000);
    let mut other = Peer::hello(&mut comp);
    app.send(&Request::TextInput {
        surface: s,
        enabled: true,
        purpose: 0,
    });
    app.pump(&mut comp);
    other.pump(&mut comp);
    assert_eq!(ime_state(&other), None);
    other.send(&Request::ImeKey { key: ImeKey::Enter });
    other.pump(&mut comp);
    app.pump(&mut comp);
    assert!(keys(&app, 28).is_empty());
}

/// A sheet of the shell with a text field (the search, the helper's page, the password of a
/// Wi-Fi): the on-screen keyboard types into it, and pressing its keys – with a finger or the
/// mouse – does not take the keyboard away from the sheet. A press beside both does.
#[test]
fn typing_on_it_leaves_a_sheet_of_the_shell_its_keyboard() {
    let mut comp = compositor(config_with(Rights::ALL), &[(800, 600)]);
    let mut osk = Peer::hello(&mut comp);
    let mut shell = Peer::hello(&mut comp);
    let edge = Edge::Top;
    surface(
        &mut shell,
        &mut comp,
        (1, Role::Panel { edge, size: 40 }),
        (800, 40),
    );
    let parent = SurfaceId(1);
    let below = Role::Popup {
        parent,
        x: 0,
        y: 40,
    };
    surface(&mut shell, &mut comp, (2, below), (300, 200));
    let sheet = SurfaceId(2);
    shell.send(&Request::ShellFocus { surface: sheet });
    shell.send(&Request::TextInput {
        surface: sheet,
        enabled: true,
        purpose: 0,
    });
    shell.pump(&mut comp);
    osk.pump(&mut comp);
    assert_eq!(ime_state(&osk), Some((true, 0)));
    surface(&mut osk, &mut comp, (2, Role::InputPanel), (800, 240));
    let (x, y) = (32_768, 54_000);
    for kind in [
        InputEventKind::TouchDown { slot: 0, x, y },
        InputEventKind::TouchUp { slot: 0 },
    ] {
        comp.inject(&[ev(kind)]);
    }
    click(&mut comp, 400.0, 500.0);
    osk.pump(&mut comp);
    let pressed = |e: &Event| matches!(e, Event::TouchDown { .. } | Event::PointerButton { .. });
    assert_eq!(osk.events.iter().filter(|e| pressed(e)).count(), 3);
    osk.send(&Request::ImeCommit { text: "m".into() });
    osk.pump(&mut comp);
    shell.pump(&mut comp);
    let typed = |e: &Event| matches!(e, Event::Text { surface, .. } if *surface == sheet);
    let lost = |e: &Event| matches!(e, Event::ShellFocusLost { .. });
    assert!(shell.events.iter().any(typed), "typed into the sheet");
    assert!(!shell.events.iter().any(lost), "and it kept the keyboard");
    assert_eq!(ime_state(&osk), Some((true, 0)));
    click(&mut comp, 700.0, 200.0);
    shell.pump(&mut comp);
    osk.pump(&mut comp);
    assert!(shell.events.iter().any(lost));
    assert_eq!(ime_state(&osk).map(|s| s.0), Some(false));
}

/// Where the window `s` begins and ends after its app `p` answered what it was asked for (each
/// window here has a number of its own).
fn follow(p: &mut Peer, comp: &mut Compositor, s: SurfaceId) -> (i32, i32) {
    p.pump(comp);
    p.draw(comp, s, 0xff0000);
    let mut windows = comp.state.windows.iter();
    let frame = windows.find(|w| w.key.surface == s).unwrap().frame;
    (frame.y, frame.max_y())
}

/// The keyboard on the screen takes its room from what is under it: on the phone the app and the
/// question of the system (its PIN stands at the bottom edge) end above it and get the room back
/// when it goes. What the person types into is never behind the keys they type with.
#[test]
fn on_the_phone_the_app_and_the_systems_question_end_above_it() {
    let mut comp = compositor(config_with(Rights::ALL), &[(400, 800)]);
    let mut shell = Peer::hello(&mut comp);
    shell.send(&Request::SetPhoneMode { on: true });
    shell.pump(&mut comp);
    let (mut app, mut system) = (Peer::hello(&mut comp), Peer::hello(&mut comp));
    let s = app.window(&mut comp, 1, 0xff0000);
    let d = system.window_role(&mut comp, 5, Role::SystemDialog, 0xffffff);
    assert_eq!(follow(&mut app, &mut comp, s), (0, 800));
    let ring = ultar_compositor::decor_marks::FRAME.ceil() as i32;
    let whole = (ring, 800 - ring);
    assert_eq!(follow(&mut system, &mut comp, d), whole);

    let mut osk = Peer::hello(&mut comp);
    surface(&mut osk, &mut comp, (2, Role::InputPanel), (400, 320));
    assert_eq!(follow(&mut app, &mut comp, s), (0, 480));
    assert_eq!(follow(&mut system, &mut comp, d), (ring, 480 - ring));
    // an app opened meanwhile as well
    let mut late = Peer::hello(&mut comp);
    let l = late.window(&mut comp, 7, 0x00ff00);
    assert_eq!(follow(&mut late, &mut comp, l), (0, 480));

    let surface = SurfaceId(2);
    osk.send(&Request::DestroySurface { surface });
    osk.pump(&mut comp);
    assert_eq!(follow(&mut app, &mut comp, s), (0, 800));
    assert_eq!(follow(&mut late, &mut comp, l), (0, 800));
    assert_eq!(follow(&mut system, &mut comp, d), whole);
    // one that covers nearly everything does not leave the apps a strip
    let panel = (3, Role::InputPanel);
    self::surface(&mut osk, &mut comp, panel, (400, 700));
    assert_eq!(follow(&mut app, &mut comp, s), (0, 800));
}

/// A sheet of the shell as well: the page of the phone between its bars gets lower – the field of
/// the helper's page stands at its lower edge – and its own height back; one that fits goes up.
#[test]
fn a_sheet_of_the_shell_ends_above_it() {
    let mut comp = compositor(config_with(Rights::ALL), &[(400, 800)]);
    let (mut shell, mut osk) = (Peer::hello(&mut comp), Peer::hello(&mut comp));
    for (id, edge, size) in [(1, Edge::Top, 32), (2, Edge::Bottom, 48)] {
        let bar = (id, Role::Panel { edge, size });
        surface(&mut shell, &mut comp, bar, (400, size));
    }
    let parent = SurfaceId(1);
    let popup = |x, y| Role::Popup { parent, x, y };
    surface(&mut shell, &mut comp, (3, popup(0, 32)), (400, 720));
    surface(&mut shell, &mut comp, (4, popup(20, 500)), (200, 200));
    let (page, menu) = (SurfaceId(3), SurfaceId(4));
    let told = |p: &mut Peer, comp: &mut Compositor, s| {
        p.pump(comp);
        let c = p.last_configure(s).unwrap();
        (c.serial, (c.width, c.height))
    };
    let at = |comp: &Compositor, s| {
        let shown = comp.state.scene();
        let rect = shown.iter().find(|p| p.key.surface == s).unwrap().content;
        (rect.y, rect.max_y())
    };
    assert_eq!((at(&comp, page), at(&comp, menu)), ((32, 752), (500, 700)));
    let own = told(&mut shell, &mut comp, menu);
    assert_eq!(own.1, (0, 0), "a popup has its own size");

    let keys = (9, Role::InputPanel);
    surface(&mut osk, &mut comp, keys, (400, 320));
    let (serial, size) = told(&mut shell, &mut comp, page);
    assert_eq!(size, (400, 448));
    shell.fill(&mut comp, page, serial, size, 0x333333);
    assert_eq!((at(&comp, page), at(&comp, menu)), ((32, 480), (280, 480)));
    assert_eq!(told(&mut shell, &mut comp, page).0, serial, "told once");
    assert_eq!(told(&mut shell, &mut comp, menu), own, "it only went up");
    // a page opened meanwhile is told as well
    surface(&mut shell, &mut comp, (5, popup(0, 32)), (400, 720));
    let late = SurfaceId(5);
    assert_eq!(told(&mut shell, &mut comp, late).1, (400, 448));
    // a lower keyboard: the page takes its own size and hears what is left of it now
    let surface = SurfaceId(9);
    osk.fill(&mut comp, surface, 0, (400, 160), 0x333333);
    let (serial, size) = told(&mut shell, &mut comp, page);
    assert_eq!(size, (0, 0));
    shell.fill(&mut comp, page, serial, (400, 720), 0x333333);
    let (serial, size) = told(&mut shell, &mut comp, page);
    assert_eq!(size, (400, 608));
    shell.fill(&mut comp, page, serial, size, 0x333333);
    assert_eq!(at(&comp, page), (32, 640));
    osk.send(&Request::DestroySurface { surface });
    osk.pump(&mut comp);
    let (serial, size) = told(&mut shell, &mut comp, page);
    assert_eq!(size, (0, 0), "its own again");
    shell.fill(&mut comp, page, serial, (400, 720), 0x333333);
    assert_eq!((at(&comp, page), at(&comp, menu)), ((32, 752), (500, 700)));
}

/// On a desktop with a touch screen: a window over the whole screen ends above the keyboard, a
/// question of the system goes up until nothing of it is covered; other windows stay.
#[test]
fn on_the_desktop_a_question_goes_up_above_it() {
    let mut comp = compositor(config_with(Rights::ALL), &[(1000, 800)]);
    let (mut app, mut system) = (Peer::hello(&mut comp), Peer::hello(&mut comp));
    let s = app.window(&mut comp, 1, 0xff0000);
    let d = system.window_role(&mut comp, 5, Role::SystemDialog, 0xffffff);
    let own = follow(&mut app, &mut comp, s);
    let (top, bottom) = follow(&mut system, &mut comp, d);
    assert!(bottom > 480, "the keyboard would cover its answers");

    let mut osk = Peer::hello(&mut comp);
    surface(&mut osk, &mut comp, (2, Role::InputPanel), (1000, 320));
    let high = bottom - top;
    assert_eq!(follow(&mut system, &mut comp, d), (480 - high, 480));
    assert_eq!(follow(&mut app, &mut comp, s), own);
    app.send(&Request::SetState {
        surface: s,
        state: ultar_surface::proto::WindowState::Maximized,
    });
    assert_eq!(follow(&mut app, &mut comp, s), (0, 480));
}
