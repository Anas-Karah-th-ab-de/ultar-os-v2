//! The free half beside a docked window (`windows.snap_suggest`, OFFEN-PLAN 11.12): the shell is
//! told when the person docked a window to one half and nothing fills the other one; the window
//! it names fills that half. Not for a quarter, a filled half, a program's own wish, or while the
//! setting is off.

mod common;

use common::*;
use ultar_compositor::geom::Rect;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, Request, Rights, Role, SurfaceId, WindowAction, WindowRules,
    WindowState,
};

const SHELL_UID: u32 = 5001;
const APP_UID: u32 = 5003;
const OTHER_UID: u32 = 5004;
const SUPER: u16 = 125;
const UP: u16 = 103;
const LEFT: u16 = 105; // physical: key code
const RIGHT: u16 = 106; // physical: key code

struct World {
    comp: Compositor,
    shell: Peer,
}

fn world(sizes: &[(u32, u32)]) -> World {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    let config = Config {
        rights,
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
    /// An app of its own with one window that has the keys: its id.
    fn app(&mut self, uid: u32) -> (Peer, u32) {
        let mut app = Peer::hello_as(&mut self.comp, uid);
        app.window(&mut self.comp, 1, 0xff0000);
        let windows = self.comp.state.shell_windows();
        let id = windows.iter().map(|w| w.id).max().unwrap();
        self.act(id, WindowAction::Activate);
        app.pump(&mut self.comp);
        (app, id)
    }

    fn act(&mut self, window: u32, action: WindowAction) {
        self.shell.send(&Request::WindowAction { window, action });
        self.shell.pump(&mut self.comp);
        assert_eq!(self.shell.error(), None);
    }

    fn beside(&mut self, window: u32, beside: u32) {
        self.shell.send(&Request::WindowBeside { window, beside });
        self.shell.pump(&mut self.comp);
        assert_eq!(self.shell.error(), None);
    }

    fn frame(&self, id: u32) -> Rect {
        let w = self.comp.state.windows.iter().find(|w| w.id == id);
        w.unwrap().frame
    }

    /// The app draws at the size it was given: only then the window has it.
    fn drawn(&mut self, app: &mut Peer) {
        app.pump(&mut self.comp);
        app.draw(&mut self.comp, SurfaceId(1), 0x00ff00);
    }

    /// Super and an arrow.
    fn dock(&mut self, arrow: u16) {
        for (code, pressed) in [(SUPER, true), (arrow, true), (arrow, false), (SUPER, false)] {
            key(&mut self.comp, code, pressed);
        }
    }

    /// The halves the shell was told of since the last call.
    fn told(&mut self) -> Vec<(u32, Rect)> {
        self.shell.pump(&mut self.comp);
        let events = self.shell.take().into_iter();
        let halves = events.filter_map(|e| match e {
            Event::FreeHalf { window, half } => {
                let (x, y, w, h) = half;
                Some((window, Rect::new(x, y, w as i32, h as i32)))
            }
            _ => None,
        });
        halves.collect()
    }
}

#[test]
fn a_docked_window_leaves_a_half_and_the_chosen_one_fills_it() {
    let mut w = world(&[(1000, 700)]);
    let (mut other, below) = w.app(OTHER_UID);
    let (mut app, id) = w.app(APP_UID);
    w.told();
    w.dock(LEFT);
    w.drawn(&mut app);
    let right = Rect::new(500, 0, 500, 700);
    assert_eq!(w.told(), [(id, right)]);
    assert_eq!(w.frame(id), Rect::new(0, 0, 500, 700));
    // it comes back when it was minimised, fills the half and has the keys
    w.act(below, WindowAction::Minimize);
    w.told();
    w.beside(below, id);
    w.drawn(&mut other);
    assert_eq!(w.frame(below), right);
    let windows = w.comp.state.shell_windows();
    let chosen = windows.iter().find(|w| w.id == below).unwrap();
    assert!(chosen.focused && chosen.state == WindowState::Normal);
    assert_eq!(w.told(), [], "it was docked by the shell: nothing to offer");
    // both halves are filled: docking again offers nothing
    w.act(id, WindowAction::Activate);
    w.dock(UP);
    w.told();
    w.act(id, WindowAction::Activate);
    w.act(id, WindowAction::ToggleMaximize);
    w.dock(LEFT);
    assert_eq!(w.told(), []);
}

#[test]
fn a_window_dragged_to_the_edge_leaves_a_half_too_a_quarter_does_not() {
    let mut w = world(&[(1000, 700)]);
    let (_app, id) = w.app(APP_UID);
    w.told();
    let drag = |w: &mut World, to: (i32, i32)| {
        let f = w.frame(id);
        move_to(&mut w.comp, f64::from(f.x + f.w / 2), f64::from(f.y + 8));
        let button = PointerButton::Primary;
        w.comp.inject(&[ev(InputEventKind::PointerButton {
            button,
            pressed: true,
        })]);
        move_to(&mut w.comp, f64::from(to.0), f64::from(to.1));
        w.comp.inject(&[ev(InputEventKind::PointerButton {
            button,
            pressed: false,
        })]);
    };
    drag(&mut w, (999, 300));
    assert_eq!(w.told(), [(id, Rect::new(0, 0, 500, 700))]);
    drag(&mut w, (0, 0));
    assert_eq!(w.told(), [], "a corner: a quarter");
    // switched off nothing is said
    let rules = WindowRules {
        snap_suggest: false,
        ..WindowRules::default()
    };
    w.shell.send(&Request::ConfigureWindows(rules));
    w.shell.pump(&mut w.comp);
    drag(&mut w, (999, 300));
    assert_eq!(w.told(), []);
}

#[test]
fn a_half_of_another_display_and_only_the_shell_fills_one() {
    let mut w = world(&[(1000, 700), (800, 600)]);
    let (mut other, below) = w.app(OTHER_UID);
    let (mut app, id) = w.app(APP_UID);
    let mut outputs = w.comp.state.layout.enabled().map(|o| o.id);
    let output = outputs.nth(1).unwrap();
    drop(outputs);
    w.shell
        .send(&Request::WindowToOutput { window: id, output });
    w.told();
    w.act(id, WindowAction::Activate);
    w.dock(RIGHT);
    w.drawn(&mut app);
    let told = w.told();
    let [(window, half)] = told[..] else {
        panic!("{told:?}");
    };
    assert_eq!((window, half.x, half.w), (id, 1000, 400));
    w.beside(below, id);
    w.drawn(&mut other);
    assert_eq!(w.frame(below), half, "on that display");
    // an app cannot
    other.take();
    other.send(&Request::WindowBeside {
        window: id,
        beside: below,
    });
    other.pump(&mut w.comp);
    assert_eq!(other.error(), Some(ErrorCode::Permission));
    // a window that is not docked has no half beside it, and none beside itself
    let before = w.frame(id);
    w.act(below, WindowAction::ToggleMaximize);
    w.beside(id, below);
    w.beside(id, id);
    w.beside(id, 99);
    assert_eq!(w.frame(id), before);
}
