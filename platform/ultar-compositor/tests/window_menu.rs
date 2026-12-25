//! The window menu (board *WindowMenu*, DESKTOP-SPEC §5.2, OFFEN-PLAN 11.14): Alt+Space and the
//! secondary button on a title bar ask the shell for it; a window stays on top of the others; one
//! is moved and resized with the arrow keys and the pointer, Escape puts it back; it goes to
//! another display.

mod common;

use common::*;
use ultar_compositor::geom::Rect;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, OutputId, Request, Rights, Role, ShellWindow, SurfaceId, WindowAction,
    WindowState,
};

const SHELL_UID: u32 = 5001;
const APP_UID: u32 = 5003;
const OTHER_UID: u32 = 5004;
const ALT: u16 = 56;
const SPACE: u16 = 57;
const ENTER: u16 = 28;
const ESC: u16 = 1;
const UP: u16 = 103;
const LEFT: u16 = 105;
const RIGHT: u16 = 106;
const DOWN: u16 = 108;
const STEP: i32 = ultar_ui::tokens::size::SCROLL_LINE as i32;

struct World {
    comp: Compositor,
    shell: Peer,
}

fn world(lang: ultar_ui::Lang, sizes: &[(u32, u32)]) -> World {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    let config = Config {
        rights,
        lang,
        ..test_config()
    };
    let mut comp = compositor(config, sizes);
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let role = Role::Panel {
        edge: Edge::Bottom,
        size: 56,
    };
    shell.send(&Request::CreateSurface {
        surface: SurfaceId(1),
        role,
    });
    shell.pump(&mut comp);
    World { comp, shell }
}

impl World {
    /// An app of its own with one window that has the keys.
    fn app(&mut self, uid: u32) -> Peer {
        let mut app = Peer::hello_as(&mut self.comp, uid);
        app.window(&mut self.comp, 1, 0xff0000);
        let id = self.list().iter().map(|w| w.id).max().unwrap();
        self.act(id, WindowAction::Activate);
        app.pump(&mut self.comp);
        app.take();
        app
    }

    fn act(&mut self, window: u32, action: WindowAction) {
        self.shell.send(&Request::WindowAction { window, action });
        self.shell.pump(&mut self.comp);
        assert_eq!(self.shell.error(), None);
    }

    /// The windows from the lowest to the uppermost.
    fn list(&self) -> Vec<ShellWindow> {
        self.comp.state.shell_windows()
    }

    fn order(&self) -> Vec<u32> {
        self.list().iter().map(|w| w.id).collect()
    }

    fn frame(&self, id: u32) -> Rect {
        let w = self.comp.state.windows.iter().find(|w| w.id == id);
        w.unwrap().frame
    }

    fn press(&mut self, code: u16) {
        key(&mut self.comp, code, true);
        key(&mut self.comp, code, false);
    }

    /// The windows whose menu the shell was asked for, and where.
    fn asked(&mut self) -> Vec<(u32, i32, i32)> {
        self.shell.pump(&mut self.comp);
        let events = self.shell.take().into_iter();
        let menus = events.filter_map(|e| match e {
            Event::WindowMenu { window, x, y } => Some((window, x, y)),
            _ => None,
        });
        menus.collect()
    }
}

fn alt_space(comp: &mut Compositor) {
    for (code, pressed) in [(ALT, true), (SPACE, true), (SPACE, false), (ALT, false)] {
        key(comp, code, pressed);
    }
}

fn button(comp: &mut Compositor, button: PointerButton) {
    for pressed in [true, false] {
        comp.inject(&[ev(InputEventKind::PointerButton { button, pressed })]);
    }
}

#[test]
fn alt_space_and_a_right_click_on_the_title_bar_ask_for_the_menu() {
    let mut w = world(ultar_ui::Lang::En, &[(800, 600)]);
    let mut app = w.app(APP_UID);
    let id = w.list()[0].id;
    let frame = w.frame(id);
    w.asked();
    alt_space(&mut w.comp);
    let below_the_bar = (id, frame.x, frame.y + ultar_compositor::decor::TITLEBAR);
    assert_eq!(w.asked(), [below_the_bar]);
    app.pump(&mut w.comp);
    let space = |e: &Event| matches!(e, Event::Key { code: SPACE, .. });
    assert!(!app.take().iter().any(space), "the key is used");
    let (x, y) = (frame.x + frame.w / 2, frame.y + 10);
    move_to(&mut w.comp, f64::from(x), f64::from(y));
    button(&mut w.comp, PointerButton::Secondary);
    assert_eq!(w.asked(), [(id, x, y)]);
    // in the window itself the button is the app's
    move_to(&mut w.comp, f64::from(x), f64::from(frame.y + 100));
    button(&mut w.comp, PointerButton::Secondary);
    assert!(w.asked().is_empty());
    // in Arabic the title bar starts on the other side
    let mut w = world(ultar_ui::Lang::Ar, &[(800, 600)]);
    let _app = w.app(APP_UID);
    let id = w.list()[0].id;
    let frame = w.frame(id);
    w.asked();
    alt_space(&mut w.comp);
    assert_eq!(w.asked()[0].1, frame.max_x());
}

#[test]
fn a_window_kept_on_top_stays_above_the_others() {
    let mut w = world(ultar_ui::Lang::En, &[(800, 600)]);
    let _one = w.app(APP_UID);
    let _two = w.app(OTHER_UID);
    let ids = w.order();
    let (one, two) = (ids[0], ids[1]);
    w.act(one, WindowAction::ToggleOnTop);
    assert_eq!(w.order(), [two, one]);
    assert!(w.list()[1].on_top && !w.list()[0].on_top);
    w.act(two, WindowAction::Activate);
    assert_eq!(w.order(), [two, one], "in use, and still below");
    assert!(w.list()[0].focused);
    // a new window comes below it too, and the keys go to a usual window first
    let mut third = w.app(5005);
    let three = w.order()[1];
    assert_eq!(w.order(), [two, three, one]);
    third.send(&Request::DestroySurface {
        surface: SurfaceId(1),
    });
    third.pump(&mut w.comp);
    assert!(w.list()[0].focused, "not the one that is only on top");
    w.act(one, WindowAction::ToggleOnTop);
    w.act(two, WindowAction::Activate);
    assert_eq!(w.order(), [one, two]);
}

#[test]
fn the_arrow_keys_move_a_window_until_enter_and_escape_puts_it_back() {
    let mut w = world(ultar_ui::Lang::En, &[(1024, 768)]);
    let mut app = w.app(APP_UID);
    let id = w.list()[0].id;
    let before = w.frame(id);
    w.act(id, WindowAction::Move);
    for code in [RIGHT, RIGHT, DOWN, LEFT, UP, DOWN] {
        w.press(code);
    }
    let there = Rect::new(before.x + STEP, before.y + STEP, before.w, before.h);
    assert_eq!(w.frame(id), there);
    w.press(ESC);
    assert_eq!(w.frame(id), before);
    app.pump(&mut w.comp);
    assert_eq!(app.take_keys(), 0, "no key reaches the app");

    w.act(id, WindowAction::Move);
    w.press(LEFT);
    w.press(ENTER);
    assert_eq!(w.frame(id).x, before.x - STEP);
    // let go: the keys are the app's again
    w.press(RIGHT);
    app.pump(&mut w.comp);
    assert_eq!(app.take_keys(), 2);
    assert_eq!(w.frame(id).x, before.x - STEP);
}

#[test]
fn the_pointer_takes_a_window_along_until_a_click() {
    let mut w = world(ultar_ui::Lang::En, &[(1024, 768)]);
    let mut app = w.app(APP_UID);
    let id = w.list()[0].id;
    let before = w.frame(id);
    let (x, y) = (f64::from(before.x + 200), f64::from(before.y + 200));
    move_to(&mut w.comp, x, y);
    w.act(id, WindowAction::Move);
    move_to(&mut w.comp, x + 30.0, y + 20.0);
    let moved = w.frame(id);
    assert!((moved.x - before.x - 30).abs() <= 1 && (moved.y - before.y - 20).abs() <= 1);
    app.pump(&mut w.comp);
    app.take();
    button(&mut w.comp, PointerButton::Primary);
    app.pump(&mut w.comp);
    let clicked = |e: &Event| matches!(e, Event::PointerButton { .. });
    assert!(!app.take().iter().any(clicked), "the click only lets go");
    move_to(&mut w.comp, x + 90.0, y + 20.0);
    assert_eq!(w.frame(id), moved);
    // a maximised window has nowhere to go
    w.act(id, WindowAction::ToggleMaximize);
    let full = w.frame(id);
    w.act(id, WindowAction::Move);
    w.press(DOWN);
    assert_eq!(w.frame(id), full);
}

#[test]
fn the_arrow_keys_resize_at_the_end_and_the_bottom() {
    for lang in [ultar_ui::Lang::En, ultar_ui::Lang::Ar] {
        let mut w = world(lang, &[(1024, 768)]);
        let mut app = w.app(APP_UID);
        let id = w.list()[0].id;
        let before = w.frame(id);
        let rtl = lang == ultar_ui::Lang::Ar;
        // away from the end edge the window gets narrower (physical arrows)
        let (narrower, wider) = if rtl { (RIGHT, LEFT) } else { (LEFT, RIGHT) };
        let draw = |w: &mut World, app: &mut Peer| {
            app.pump(&mut w.comp);
            app.draw(&mut w.comp, SurfaceId(1), 0x00ff00);
        };
        w.act(id, WindowAction::Resize);
        for code in [narrower, narrower, UP, wider] {
            w.press(code);
        }
        draw(&mut w, &mut app);
        let now = w.frame(id);
        assert_eq!((now.w, now.h), (before.w - STEP, before.h - STEP));
        assert_eq!(now.y, before.y);
        if rtl {
            assert_eq!(now.max_x(), before.max_x(), "the start side stays");
        } else {
            assert_eq!(now.x, before.x, "the start side stays");
        }
        w.press(ESC);
        draw(&mut w, &mut app);
        assert_eq!(w.frame(id), before);
    }
}

#[test]
fn a_window_goes_to_another_display_as_it_is() {
    let mut w = world(ultar_ui::Lang::En, &[(1024, 768), (1280, 720)]);
    let mut app = w.app(APP_UID);
    let id = w.list()[0].id;
    let from = w.list()[0].output;
    let outputs: Vec<OutputId> = w.comp.state.layout.enabled().map(|o| o.id).collect();
    let to = *outputs.iter().find(|o| **o != from).unwrap();
    let send = |w: &mut World, output| {
        w.shell
            .send(&Request::WindowToOutput { window: id, output });
        w.shell.pump(&mut w.comp);
    };
    send(&mut w, to);
    assert_eq!(w.list()[0].output, to);
    w.act(id, WindowAction::ToggleMaximize);
    send(&mut w, from);
    app.pump(&mut w.comp);
    app.draw(&mut w.comp, SurfaceId(1), 0x00ff00);
    let there = &w.list()[0];
    assert_eq!((there.output, there.state), (from, WindowState::Maximized));
    // a display that went meanwhile changes nothing; an app has no say
    send(&mut w, OutputId(99));
    assert_eq!(w.list()[0].output, from);
    app.send(&Request::WindowToOutput {
        window: id,
        output: to,
    });
    app.pump(&mut w.comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
}
