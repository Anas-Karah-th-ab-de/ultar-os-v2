//! What the settings of windows, workspaces and an untouched device do, over the real protocol:
//! `Request::ConfigureIdle` (dimmed, dark, locked), `Request::KeepAwake`,
//! `Request::ConfigureWindows` (focus under the pointer, the hot corner, Alt+Tab over all
//! workspaces, a fixed number of workspaces, other displays) and `Request::ConfigureDwell`.

mod common;

use common::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_compositor::backend::Headless;
use ultar_compositor::{Clock, Compositor, Config, RightsTable};
use ultar_surface::proto::{
    Edge, ErrorCode, Event, IdleTimes, Request, Rights, Role, SurfaceId, WindowRules,
};

const SHELL_UID: u32 = 5001;
const LOCK_UID: u32 = 5002;
const APP_UID: u32 = 5003;
const DISPLAY_UID: u32 = 5004;

const ALT: u16 = 56;
const TAB: u16 = 15;
const S: u64 = 1000;

/// A clock the test sets.
#[derive(Clone, Default)]
struct Hand(Arc<AtomicU64>);

impl Clock for Hand {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

struct World {
    comp: Compositor,
    clock: Hand,
    shell: Peer,
    lock: Peer,
    app: Peer,
    display: Peer,
}

fn world(sizes: &[(u32, u32)]) -> World {
    let mut rights = RightsTable::default();
    rights.grant(SHELL_UID, Rights::SHELL);
    rights.grant(LOCK_UID, Rights::LOCK_SCREEN);
    rights.grant(DISPLAY_UID, Rights::OUTPUT_CONFIG);
    let config = Config {
        rights,
        ..test_config()
    };
    let clock = Hand::default();
    clock.0.store(S, Ordering::SeqCst);
    let screen = Box::new(Headless::new(sizes));
    let mut comp = Compositor::new(config, screen, Box::new(clock.clone()));
    let mut shell = Peer::hello_as(&mut comp, SHELL_UID);
    let role = Role::Panel {
        edge: Edge::Bottom,
        size: 56,
    };
    shell.window_role(&mut comp, 1, role, 0x101010);
    let lock = Peer::hello_as(&mut comp, LOCK_UID);
    let app = Peer::hello_as(&mut comp, APP_UID);
    let display = Peer::hello_as(&mut comp, DISPLAY_UID);
    World {
        comp,
        clock,
        shell,
        lock,
        app,
        display,
    }
}

impl World {
    fn tell(&mut self, request: Request) {
        self.display.send(&request);
        self.display.pump(&mut self.comp);
        assert_eq!(self.display.error(), None);
    }

    fn wait(&mut self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
        for _ in 0..3 {
            self.comp.dispatch(Some(Duration::ZERO)).unwrap();
        }
    }

    fn pixel(&mut self, x: u32, y: u32) -> u32 {
        self.comp.render_now();
        let frame = self.comp.frame(ultar_surface::proto::OutputId(0)).unwrap();
        frame.data()[(y * frame.width() + x) as usize] & 0xff_ffff
    }

    fn focus(&self) -> Option<u32> {
        self.comp.state.focus.map(|k| k.surface.0)
    }

    /// How often the shell was asked for the overview since the last look.
    fn overviews(&mut self) -> usize {
        self.shell.pump(&mut self.comp);
        let asked = |e: &Event| matches!(e, Event::ShellKey { code: TAB, .. });
        self.shell.take().iter().filter(|e| asked(e)).count()
    }
}

fn times(screen_off_s: u32, dim_s: u32, lock_s: u32) -> Request {
    Request::ConfigureIdle(IdleTimes {
        screen_off_s,
        dim_s,
        lock_s,
    })
}

#[test]
fn an_untouched_device_dims_locks_and_goes_dark() {
    let mut w = world(&[(800, 600)]);
    w.app.window(&mut w.comp, 1, 0xff0000);
    let lit = w.pixel(400, 300);
    w.tell(times(300, 120, 200));
    w.wait(119 * S);
    assert_eq!(w.pixel(400, 300), lit);
    w.wait(S);
    assert!(w.pixel(400, 300) >> 16 < (lit >> 16) / 2, "dimmed");
    // touching the pointer is enough, and the program gets it
    move_to(&mut w.comp, 400.0, 300.0);
    w.wait(1);
    assert_eq!(w.pixel(400, 300), lit);
    w.wait(200 * S);
    assert!(w.comp.state.locked(), "as with Super+L");
    w.lock.pump(&mut w.comp);
    let told = |e: &Event| matches!(e, Event::SessionLocked { locked: true });
    assert!(w.lock.take().iter().any(told));
    assert!(!w.comp.state.session.manage.idle.dark);
    w.wait(100 * S);
    assert!(w.comp.state.session.manage.idle.dark);
}

#[test]
fn a_film_that_can_be_seen_keeps_the_device_awake() {
    let mut w = world(&[(800, 600)]);
    let film = w.app.window(&mut w.comp, 1, 0xff0000);
    w.tell(times(300, 120, 200));
    let watch = |on| Request::KeepAwake { surface: film, on };
    w.app.send(&watch(true));
    w.app.pump(&mut w.comp);
    for _ in 0..20 {
        w.wait(60 * S);
    }
    let idle = |w: &World| (w.comp.state.locked(), w.comp.state.session.visual.dim);
    assert_eq!(idle(&w), (false, false));
    // on another workspace nobody sees it
    w.shell.send(&Request::SwitchWorkspace { index: 1 });
    w.shell.pump(&mut w.comp);
    w.wait(120 * S);
    assert_eq!(idle(&w), (false, true));
    w.shell.send(&Request::SwitchWorkspace { index: 0 });
    w.shell.pump(&mut w.comp);
    w.wait(1);
    assert_eq!(idle(&w), (false, false));
    // its end starts the time, and so does the end of its window
    w.app.send(&watch(false));
    w.app.pump(&mut w.comp);
    w.wait(200 * S);
    assert_eq!(idle(&w), (true, true));
    // no client speaks for the window of another, and an app may not set the times
    w.shell.send(&watch(true));
    w.shell.pump(&mut w.comp);
    assert_eq!(w.shell.error(), Some(ErrorCode::UnknownObject));
    w.app.send(&times(0, 0, 0));
    w.app.pump(&mut w.comp);
    assert_eq!(w.app.error(), Some(ErrorCode::Permission));
}

#[test]
fn the_window_under_the_pointer_gets_the_keys_without_coming_forward() {
    let mut w = world(&[(1280, 800)]);
    for id in [1, 2] {
        w.app.window(&mut w.comp, id, 0x00ff00);
    }
    for (i, x) in [(0, 40), (1, 700)] {
        let frame = ultar_compositor::geom::Rect::new(x, 60, 500, 400);
        w.comp.state.windows[i].frame = frame;
    }
    let top = w.comp.state.windows[1].key;
    w.comp.state.focus_window(top);
    move_to(&mut w.comp, 200.0, 250.0);
    assert_eq!(w.focus(), Some(2), "by click only");
    w.tell(Request::ConfigureWindows(WindowRules {
        focus_follows: true,
        ..WindowRules::default()
    }));
    move_to(&mut w.comp, 210.0, 250.0);
    assert_eq!(w.focus(), Some(1));
    assert_eq!(w.comp.state.windows[1].key, top, "the pile stays");
    move_to(&mut w.comp, 900.0, 250.0);
    assert_eq!(w.focus(), Some(2));
    // over the free background the last one keeps them
    move_to(&mut w.comp, 600.0, 20.0);
    assert_eq!(w.focus(), Some(2));
}

#[test]
fn the_hot_corner_opens_the_overview_once_until_it_is_left() {
    let mut w = world(&[(1280, 800)]);
    move_to(&mut w.comp, 0.0, 0.0);
    assert_eq!(w.overviews(), 0, "off by default");
    move_to(&mut w.comp, 300.0, 300.0);
    w.tell(Request::ConfigureWindows(WindowRules {
        hot_corner: true,
        ..WindowRules::default()
    }));
    move_to(&mut w.comp, 0.0, 0.0);
    move_to(&mut w.comp, 5.0, 5.0);
    move_to(&mut w.comp, 0.0, 0.0);
    assert_eq!(w.overviews(), 1);
    move_to(&mut w.comp, 300.0, 300.0);
    move_to(&mut w.comp, 0.0, 0.0);
    assert_eq!(w.overviews(), 1);
    w.comp.state.lock();
    move_to(&mut w.comp, 300.0, 300.0);
    move_to(&mut w.comp, 0.0, 0.0);
    assert_eq!(w.overviews(), 0, "not on the lock screen");
}

#[test]
fn alt_tab_walks_all_workspaces_or_the_shown_one_only() {
    let mut w = world(&[(1280, 800)]);
    w.app.window(&mut w.comp, 1, 0xff0000);
    w.shell.send(&Request::SwitchWorkspace { index: 1 });
    w.shell.pump(&mut w.comp);
    w.app.window(&mut w.comp, 2, 0x00ff00);
    let alt_tab = |w: &mut World| {
        for (code, down) in [(ALT, true), (TAB, true), (TAB, false), (ALT, false)] {
            key(&mut w.comp, code, down);
        }
        (w.focus(), w.comp.state.workspaces().current)
    };
    let second = w.comp.state.windows[1].key;
    w.comp.state.focus_window(second);
    assert_eq!(alt_tab(&mut w), (Some(1), 0), "its workspace comes with it");
    assert_eq!(alt_tab(&mut w), (Some(2), 1));
    w.tell(Request::ConfigureWindows(WindowRules {
        cycle_here: true,
        ..WindowRules::default()
    }));
    assert_eq!(alt_tab(&mut w), (Some(2), 1));
}

#[test]
fn a_fixed_number_of_workspaces_neither_grows_nor_shrinks() {
    let mut w = world(&[(1280, 800)]);
    let fixed = |workspaces| {
        Request::ConfigureWindows(WindowRules {
            workspaces,
            ..WindowRules::default()
        })
    };
    let state = |w: &World| {
        let ws = w.comp.state.workspaces();
        (ws.current, ws.count)
    };
    w.tell(fixed(3));
    assert_eq!(state(&w), (0, 3), "empty ones stay");
    w.shell.send(&Request::SwitchWorkspace { index: 2 });
    w.shell.pump(&mut w.comp);
    w.app.window(&mut w.comp, 1, 0xff0000);
    w.shell.send(&Request::SwitchWorkspace { index: 3 });
    w.shell.pump(&mut w.comp);
    assert_eq!(w.shell.error(), Some(ErrorCode::Limit), "none is added");
    assert_eq!(state(&w), (2, 3));
    // fewer: the windows of the last ones join the last that is left
    w.tell(fixed(2));
    assert_eq!(state(&w), (1, 2));
    assert_eq!(w.comp.state.windows[0].place.workspace, 1);
    assert!(w.comp.state.windows[0].visible());
    w.tell(fixed(0));
    assert_eq!(state(&w), (1, 2), "as many as needed again");
}

#[test]
fn windows_on_another_display_stay_when_the_workspace_changes() {
    let mut w = world(&[(1000, 700), (1000, 700)]);
    let red = w.app.window(&mut w.comp, 1, 0xff0000);
    let other = w.comp.state.layout.enabled().nth(1).unwrap().logical_rect();
    let there = ultar_compositor::geom::Rect::new(other.x + 50, other.y + 50, 400, 300);
    w.comp.state.windows[0].frame = there;
    let switch = |w: &mut World, index| {
        w.shell.send(&Request::SwitchWorkspace { index });
        w.shell.pump(&mut w.comp);
        w.comp.state.windows[0].visible()
    };
    assert!(switch(&mut w, 1), "it stays");
    assert_eq!(w.comp.state.windows[0].place.workspace, 1);
    w.tell(Request::ConfigureWindows(WindowRules {
        primary_only: false,
        ..WindowRules::default()
    }));
    assert!(!switch(&mut w, 0), "every display has workspaces");
    assert!(switch(&mut w, 1));
    assert_eq!(red, SurfaceId(1));
}

#[test]
fn a_resting_pointer_clicks_what_it_rests_on() {
    let mut w = world(&[(800, 600)]);
    let window = w.app.window(&mut w.comp, 1, 0xff0000);
    let clicks = |w: &mut World| {
        w.app.pump(&mut w.comp);
        let events = w.app.take();
        let of_window = events.iter().filter(|e| {
            matches!(e, Event::PointerButton { surface, .. } if *surface == window)
        });
        of_window.count()
    };
    move_to(&mut w.comp, 400.0, 300.0);
    w.wait(5 * S);
    assert_eq!(clicks(&mut w), 0, "off by default");
    w.tell(Request::ConfigureDwell { ms: 800 });
    w.wait(5 * S);
    assert_eq!(clicks(&mut w), 0, "it did not move since");
    move_to(&mut w.comp, 420.0, 300.0);
    w.wait(700);
    move_to(&mut w.comp, 422.0, 301.0);
    w.wait(99);
    assert_eq!(clicks(&mut w), 0);
    w.wait(1);
    assert_eq!(clicks(&mut w), 2, "pressed and released");
    w.wait(5 * S);
    assert_eq!(clicks(&mut w), 0, "once");
}
