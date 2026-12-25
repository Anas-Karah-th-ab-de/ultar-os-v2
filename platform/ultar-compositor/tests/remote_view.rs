//! Showing one window or the screen to another device (`ui.remote-input`, OFFEN-PLAN 6.7):
//! what is in the picture, how far the viewer's hand reaches, text in every script, the lock,
//! what is let go at the end, and the frame that says "somebody sees this".

mod common;

use common::*;
use std::time::Duration;
use ultar_compositor::geom::Rect;
use ultar_compositor::keymap::Layout as KeyLayout;
use ultar_compositor::viewed_frame;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, Modifiers, OutputId, Request, Role, SurfaceId, ViewerInput, WindowState,
};

const SCREEND: u32 = 843;
const SHELL: u32 = 816;
const DIALOG: u32 = 815;
const LOCK: u32 = 814;
const APP: u32 = 20_003;
const LEFT: u16 = 0x110;
const RED: u32 = 0x00ff_0000;
const BLUE: u32 = 0x0000_00ff;
const GREEN: u32 = 0x0000_ff00;

fn desktop() -> Compositor {
    let rights = RightsTable::parse(
        "843 = \"ui.capture, ui.remote-input\"\n816 = \"ui.shell\"\n\
         815 = \"ui.system-dialog\"\n814 = \"ui.lock-screen\"\n",
    )
    .unwrap();
    compositor(
        Config {
            rights,
            ..test_config()
        },
        &[(1000, 700)],
    )
}

/// The picture a capture sent: width, height, pixels `0xRRGGBB`; `None`: nothing came.
fn picture(p: &mut Peer, comp: &mut Compositor, ask: Request) -> Option<(u32, u32, Vec<u32>)> {
    p.take();
    p.send(&ask);
    let mut rows = Vec::new();
    for _ in 0..64 {
        p.pump(comp);
        comp.dispatch(Some(Duration::ZERO)).unwrap();
        for e in p.take() {
            let Event::CaptureData {
                width,
                height,
                data,
                last,
                ..
            } = e
            else {
                continue;
            };
            rows.extend(
                data.chunks_exact(4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & 0xff_ffff),
            );
            if last {
                return Some((width, height, rows));
            }
        }
    }
    None
}

fn window(window: u32, raise: bool) -> Request {
    Request::CaptureWindow { window, raise }
}

/// The id of the window that opened last.
fn newest(comp: &Compositor) -> u32 {
    let apps = comp.state.windows.iter().filter(|w| !w.secure);
    apps.map(|w| w.id).max().unwrap()
}

fn index(comp: &Compositor, id: u32) -> usize {
    comp.state.windows.iter().position(|w| w.id == id).unwrap()
}

fn content(comp: &Compositor, id: u32) -> Rect {
    comp.state.windows[index(comp, id)].content()
}

fn to_front(comp: &mut Compositor, id: u32) {
    let key = comp.state.windows[index(comp, id)].key;
    comp.state.focus_window(key);
}

fn does(viewer: &mut Peer, comp: &mut Compositor, window: u32, input: ViewerInput) {
    viewer.send(&Request::ViewerInput { window, input });
    viewer.pump(comp);
}

fn click(viewer: &mut Peer, comp: &mut Compositor, window: u32, (x, y): (u32, u32)) {
    does(viewer, comp, window, ViewerInput::Move { x, y });
    for down in [true, false] {
        does(
            viewer,
            comp,
            window,
            ViewerInput::Button { code: LEFT, down },
        );
    }
}

fn presses(p: &mut Peer, comp: &mut Compositor) -> Vec<bool> {
    p.pump(comp);
    let button = |e: Event| match e {
        Event::PointerButton { pressed, .. } => Some(pressed),
        _ => None,
    };
    p.take().into_iter().filter_map(button).collect()
}

/// (code, state, character) of the keys that arrived.
fn keys(p: &mut Peer, comp: &mut Compositor) -> Vec<(u16, u8, u32)> {
    p.pump(comp);
    let key = |e: &Event| match e {
        Event::Key {
            code,
            state,
            character,
            ..
        } => Some((*code, *state, *character)),
        _ => None,
    };
    let found = p.events.iter().filter_map(key).collect();
    p.events.retain(|e| key(e).is_none());
    found
}

fn texts(p: &mut Peer, comp: &mut Compositor) -> Vec<String> {
    p.pump(comp);
    let text = |e: &Event| match e {
        Event::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    let found = p.events.iter().filter_map(text).collect();
    p.events.retain(|e| text(e).is_none());
    found
}

#[test]
fn a_window_is_shown_with_its_menu_even_when_another_covers_it() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    let s = app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let menu = SurfaceId(2);
    let role = Role::Popup {
        parent: s,
        x: 10,
        y: 20,
    };
    app.send(&Request::CreateSurface {
        surface: menu,
        role,
    });
    app.pump(&mut comp);
    app.fill(&mut comp, menu, 0, (30, 40), GREEN);
    let mut other = Peer::hello_as(&mut comp, APP + 1);
    other.window(&mut comp, 1, BLUE);
    let above = newest(&comp);
    to_front(&mut comp, above);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    let shown = content(&comp, id);
    assert!(content(&comp, above).intersect(&shown).is_some());
    let (w, h, px) = picture(&mut viewer, &mut comp, window(id, false)).unwrap();
    assert_eq!((w as i32, h as i32), (shown.w, shown.h));
    let at = |x: u32, y: u32| px[(y * w + x) as usize];
    assert_eq!(at(2, 2), RED);
    assert_eq!(at(12, 22), GREEN, "its menu, where it stands");
    assert!(!px.contains(&BLUE), "nothing of the window above it");
    // minimised it still shows what its app drew last; raised it comes back in front
    let at = index(&comp, id);
    comp.state
        .set_window_state(at, WindowState::Minimized, None);
    assert!(picture(&mut viewer, &mut comp, window(id, false)).is_some());
    assert_ne!(comp.state.windows.last().unwrap().id, id);
    assert!(picture(&mut viewer, &mut comp, window(id, true)).is_some());
    let last = comp.state.windows.last().unwrap();
    assert_eq!((last.id, last.visible()), (id, true));
}

#[test]
fn a_window_that_is_gone_and_a_system_dialog_have_no_picture() {
    let mut comp = desktop();
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    let mut dialog = Peer::hello_as(&mut comp, DIALOG);
    dialog.window_role(&mut comp, 1, Role::SystemDialog, 0xffffff);
    let secure = comp.state.windows.last().unwrap().id;
    for id in [secure, 4711] {
        let nothing = picture(&mut viewer, &mut comp, window(id, true)).unwrap();
        assert_eq!(nothing, (0, 0, Vec::new()));
    }
    // the question which window may be seen never lists the dialog itself
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    dialog.take();
    dialog.send(&Request::ListWindows);
    dialog.pump(&mut comp);
    let list = dialog.take().into_iter().find_map(|e| match e {
        Event::WindowList { windows } => Some(windows),
        _ => None,
    });
    let ids: Vec<u32> = list.unwrap().iter().map(|w| w.id).collect();
    assert_eq!(ids, [id]);
}

#[test]
fn only_the_right_shows_and_operates() {
    for ask in [
        window(1, false),
        Request::ViewerInput {
            window: 0,
            input: ViewerInput::Move { x: 1, y: 1 },
        },
    ] {
        for uid in [APP, SHELL, DIALOG] {
            let mut comp = desktop();
            let mut p = Peer::hello_as(&mut comp, uid);
            p.send(&ask);
            p.pump(&mut comp);
            assert_eq!(p.error(), Some(ErrorCode::Permission), "{uid}");
        }
    }
}

#[test]
fn the_hand_of_the_viewer_stays_in_the_window() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    app.take();
    click(&mut viewer, &mut comp, id, (5, 5));
    assert_eq!(presses(&mut app, &mut comp), [true, false]);
    let here = content(&comp, id);
    let pointer = (comp.state.pointer.x, comp.state.pointer.y);
    assert_eq!(
        pointer,
        (f64::from(here.x) + 5.5, f64::from(here.y) + 5.5)
    );
    // another window comes to lie over the place: the press goes nowhere
    let mut other = Peer::hello_as(&mut comp, APP + 1);
    other.window(&mut comp, 1, BLUE);
    let above = newest(&comp);
    to_front(&mut comp, above);
    let over = content(&comp, above);
    let (x, y) = (over.x + over.w / 2 - here.x, over.y + over.h / 2 - here.y);
    assert!(here.contains(here.x + x, here.y + y), "they overlap");
    other.take();
    app.take();
    click(&mut viewer, &mut comp, id, (x as u32, y as u32));
    assert!(presses(&mut app, &mut comp).is_empty());
    assert!(presses(&mut other, &mut comp).is_empty(), "not the other's");
    assert_eq!((comp.state.pointer.x, comp.state.pointer.y), pointer);
    // keys and text only while the window is typed in; nothing for the window above
    let press = |code, down| ViewerInput::Key { code, down };
    does(&mut viewer, &mut comp, id, press(28, true));
    does(&mut viewer, &mut comp, id, ViewerInput::Text("a".into()));
    assert!(keys(&mut other, &mut comp).is_empty());
    assert!(keys(&mut app, &mut comp).is_empty());
}

#[test]
fn shortcuts_of_the_desktop_stay_out_of_one_window() {
    let mut comp = desktop();
    let mut shell = Peer::hello_as(&mut comp, SHELL);
    let bar = SurfaceId(1);
    let role = Role::Panel {
        edge: Edge::Bottom,
        size: 48,
    };
    shell.send(&Request::CreateSurface { surface: bar, role });
    shell.pump(&mut comp);
    shell.draw(&mut comp, bar, GREEN);
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    let mut tap = |comp: &mut Compositor, window: u32, code: u16| {
        for down in [true, false] {
            does(&mut viewer, comp, window, ViewerInput::Key { code, down });
        }
    };
    app.take();
    shell.take();
    tap(&mut comp, id, 125);
    let asked = |shell: &mut Peer, comp: &mut Compositor| {
        shell.pump(comp);
        let seen = shell.take();
        seen.iter().any(|e| matches!(e, Event::ShellKey { .. }))
    };
    assert!(!asked(&mut shell, &mut comp), "Super stays in the window");
    assert_eq!(keys(&mut app, &mut comp), [(125, 1, 0), (125, 0, 0)]);
    // on the whole screen it is the person's own hand
    tap(&mut comp, 0, 125);
    assert!(asked(&mut shell, &mut comp), "the shell hears Super");
}

#[test]
fn text_arrives_in_every_script_whatever_the_layout() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    let s = app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    app.take();
    // nothing takes text: letters come as the keys they stand on
    does(&mut viewer, &mut comp, id, ViewerInput::Text("aش".into()));
    let (a, sheen) = (u32::from('a'), u32::from('ش'));
    assert_eq!(
        keys(&mut app, &mut comp),
        [(30, 1, a), (30, 0, 0), (30, 1, sheen), (30, 0, 0)]
    );
    // a text field: the text itself, on the screen and in the window
    app.send(&Request::TextInput {
        surface: s,
        enabled: true,
        purpose: 0,
    });
    app.pump(&mut comp);
    for window in [id, 0] {
        let text = ViewerInput::Text("مرحبا ü".into());
        does(&mut viewer, &mut comp, window, text);
        assert_eq!(texts(&mut app, &mut comp), ["مرحبا ü"], "{window}");
    }
    // Ctrl+C is a key with the Latin letter
    let press = |code, down| ViewerInput::Key { code, down };
    for (code, down) in [(29, true), (46, true), (46, false), (29, false)] {
        does(&mut viewer, &mut comp, id, press(code, down));
    }
    let typed = keys(&mut app, &mut comp);
    assert_eq!(typed[1], (46, 1, u32::from('c')));
    assert_eq!(comp.state.keyboard.modifiers & Modifiers::CTRL, 0);
}

/// Ctrl+Z of the viewer is Ctrl+Z here, also where the keyboard has Y in that place: the codes
/// of a shortcut are places on a US keyboard, not on this one.
#[test]
fn a_shortcut_means_its_letter_on_a_german_keyboard_too() {
    let mut comp = desktop();
    comp.state.config.layouts = vec![KeyLayout::German];
    comp.state.keyboard.layout_index = 0;
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    app.take();
    for window in [id, 0] {
        for (code, down) in [(29, true), (44, true), (44, false), (29, false)] {
            let press = ViewerInput::Key { code, down };
            does(&mut viewer, &mut comp, window, press);
        }
        let typed = keys(&mut app, &mut comp);
        assert_eq!(typed[1], (44, 1, u32::from('z')), "window {window}");
    }
    // the hand on this device still has its own layout
    for code in [29, 44] {
        key(&mut comp, code, true);
    }
    let typed = keys(&mut app, &mut comp);
    assert_eq!(typed[1], (44, 1, u32::from('y')));
}

fn lock(comp: &mut Compositor) -> Peer {
    let mut lock = Peer::hello_as(comp, LOCK);
    let s = SurfaceId(1);
    lock.send(&Request::CreateSurface {
        surface: s,
        role: Role::Lock,
    });
    lock.pump(comp);
    lock.draw(comp, s, 0x101010);
    assert!(comp.state.locked());
    lock
}

#[test]
fn nothing_is_shown_or_typed_while_the_session_is_locked() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    let mut locked = lock(&mut comp);
    assert!(picture(&mut viewer, &mut comp, window(id, true)).is_none());
    let before = (comp.state.pointer.x, comp.state.pointer.y);
    locked.take();
    for window in [0, id] {
        click(&mut viewer, &mut comp, window, (40, 40));
        let digit = ViewerInput::Text("1".into());
        does(&mut viewer, &mut comp, window, digit);
        let enter = ViewerInput::Key {
            code: 28,
            down: true,
        };
        does(&mut viewer, &mut comp, window, enter);
    }
    assert!(keys(&mut locked, &mut comp).is_empty());
    assert!(texts(&mut locked, &mut comp).is_empty());
    assert!(presses(&mut locked, &mut comp).is_empty());
    assert_eq!((comp.state.pointer.x, comp.state.pointer.y), before);
    assert_eq!(comp.state.shown(), None, "no frame on the lock screen");
}

#[test]
fn what_the_viewer_holds_is_let_go_when_its_client_ends() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    for window_id in [id, 0] {
        let mut viewer = Peer::hello_as(&mut comp, SCREEND);
        picture(&mut viewer, &mut comp, window(id, true)).unwrap();
        let at = content(&comp, id);
        let (x, y) = if window_id == 0 {
            (at.x as u32 + 5, at.y as u32 + 5)
        } else {
            (5, 5)
        };
        app.take();
        let press = |code, down| ViewerInput::Key { code, down };
        does(&mut viewer, &mut comp, window_id, press(29, true));
        does(&mut viewer, &mut comp, window_id, press(46, true));
        let there = ViewerInput::Move { x, y };
        does(&mut viewer, &mut comp, window_id, there);
        let down = ViewerInput::Button {
            code: LEFT,
            down: true,
        };
        does(&mut viewer, &mut comp, window_id, down);
        assert_eq!(comp.state.pointer.held, 1);
        drop(viewer);
        app.pump(&mut comp);
        let ups = |e: &&Event| matches!(e, Event::Key { state: 0, .. });
        assert_eq!(app.events.iter().filter(ups).count(), 2, "{window_id}");
        assert_eq!(presses(&mut app, &mut comp), [true, false], "{window_id}");
        assert_eq!(comp.state.pointer.held, 0);
        assert_eq!(comp.state.keyboard.modifiers, 0);
    }
}

#[test]
fn a_frame_says_what_is_seen_until_the_client_ends() {
    let mut comp = desktop();
    let mut app = Peer::hello_as(&mut comp, APP);
    app.window(&mut comp, 1, RED);
    let id = newest(&comp);
    let frame = comp.state.windows.last().unwrap().frame;
    let blue = viewed_frame::color(&comp.state) & 0xff_ffff;
    let look = |comp: &mut Compositor, x: i32, y: i32| {
        comp.render_now();
        comp.frame(OutputId(0)).unwrap().pixel(x, y).unwrap() & 0xff_ffff
    };
    let edge = (1, 350);
    let ring = (frame.x + 1, frame.y + frame.h / 2);
    let mut viewer = Peer::hello_as(&mut comp, SCREEND);
    assert_ne!(look(&mut comp, edge.0, edge.1), blue, "nobody sees it");
    picture(&mut viewer, &mut comp, window(id, true)).unwrap();
    assert_eq!(look(&mut comp, ring.0, ring.1), blue, "around the window");
    assert_ne!(look(&mut comp, edge.0, edge.1), blue, "not the screen");
    let output = OutputId(0);
    picture(&mut viewer, &mut comp, Request::Capture { output }).unwrap();
    assert_eq!(look(&mut comp, edge.0, edge.1), blue, "around the screen");
    assert_ne!(look(&mut comp, ring.0, ring.1), blue);
    drop(viewer);
    app.pump(&mut comp);
    assert_ne!(look(&mut comp, edge.0, edge.1), blue, "over");
}
