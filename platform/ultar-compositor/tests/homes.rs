//! Windows and displays that come and go (`display.remember_window_positions`): a window goes
//! along with its display, and the windows of one that was unplugged are back where they stood
//! when it comes again – free, docked and over the whole screen. What the person moved
//! meanwhile stays, and so does everything while the setting is off.

mod common;

use common::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use ultar_compositor::backend::{Backend, BackendOutput, Hotplug};
use ultar_compositor::geom::Rect;
use ultar_compositor::output::DisplayMode;
use ultar_compositor::pixels::Image;
use ultar_compositor::{Clock, Compositor, Config, RightsTable};
use ultar_hal::{HalError, InputEvent};
use ultar_surface::proto::{
    Dock, PlacesRequest, Request, Rights, Spot, SurfaceId, WindowPlace, WindowRules, WindowState,
};

const SHELL: u32 = 5001;
const APP: u32 = 5003;
/// The apps on the second display, bottom to top: free, docked, over the whole screen, put away.
const APPS: [&str; 4] = ["org.a.free", "org.a.docked", "org.a.full", "org.a.away"];

type Plugs = Arc<Mutex<(Vec<BackendOutput>, Vec<Hotplug>)>>;

struct Plugged(Plugs);

impl Backend for Plugged {
    fn outputs(&self) -> Vec<BackendOutput> {
        self.0.lock().unwrap().0.clone()
    }
    fn present(&mut self, _: u32, _: &Image, _: &[Rect]) -> Result<(), HalError> {
        Ok(())
    }
    fn input_fds(&self) -> Vec<std::os::fd::BorrowedFd<'_>> {
        Vec::new()
    }
    fn read_input(&mut self) -> Vec<InputEvent> {
        Vec::new()
    }
    fn hotplug(&mut self) -> Vec<Hotplug> {
        std::mem::take(&mut self.0.lock().unwrap().1)
    }
}

struct TestClock(Arc<AtomicU64>);

impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The main display (1280 × 800) and a second one beside it.
struct Desk {
    comp: Compositor,
    plugs: Plugs,
    clock: Arc<AtomicU64>,
    shell: Peer,
    apps: Vec<Peer>,
}

fn output(hal: u32, connector: &str, serial: u32, size: (u32, u32)) -> BackendOutput {
    let mut o = BackendOutput {
        hal,
        name: connector.into(),
        width: size.0,
        height: size.1,
        refresh_millihertz: 60_000,
        ..BackendOutput::default()
    };
    o.identity.serial = serial;
    o
}

fn second() -> BackendOutput {
    output(1, "HDMI-1", 77, (1000, 700))
}

impl Desk {
    fn new() -> Desk {
        let mut rights = RightsTable::default();
        rights.grant(SHELL, Rights::SHELL);
        let config = Config {
            rights,
            ..test_config()
        };
        let both = vec![output(0, "eDP-1", 0, (1280, 800)), second()];
        let plugs: Plugs = Arc::new(Mutex::new((both, Vec::new())));
        let clock = Arc::new(AtomicU64::new(1_000));
        let mut comp = Compositor::new(
            config,
            Box::new(Plugged(plugs.clone())),
            Box::new(TestClock(clock.clone())),
        );
        let shell = Peer::hello_as(&mut comp, SHELL);
        Desk {
            comp,
            plugs,
            clock,
            shell,
            apps: Vec::new(),
        }
    }

    /// The person opens `app` and puts it there.
    fn open(&mut self, app: &str, spot: Spot, display: u8) {
        let mut peer = Peer::hello_app(&mut self.comp, APP, app);
        person_asks(&mut self.comp);
        peer.window(&mut self.comp, 1, 0x20_4060);
        self.apps.push(peer);
        self.put(app, spot, display);
    }

    fn put(&mut self, app: &str, spot: Spot, display: u8) {
        let place = WindowPlace {
            app_id: app.into(),
            spot,
            display,
            workspace: 0,
        };
        let put = Request::Places(PlacesRequest::Put(vec![place]));
        self.shell.send(&put);
        self.shell.pump(&mut self.comp);
        self.draw();
    }

    /// [`APPS`] on the second display.
    fn arrange(&mut self) {
        let part = |x, y, w, h| Spot::Free { x, y, w, h };
        self.open(APPS[0], part(1_000, 2_000, 6_000, 5_000), 1);
        self.open(APPS[1], Spot::Docked(Dock::Right), 1); // physical
        self.open(APPS[2], Spot::Full, 1);
        self.open(APPS[3], part(3_000, 1_000, 5_000, 4_000), 1);
        let i = self.comp.state.windows.len() - 1;
        self.comp
            .state
            .set_window_state(i, WindowState::Minimized, None);
    }

    /// Every app draws in the size it was told last.
    fn draw(&mut self) {
        for app in &mut self.apps {
            app.pump(&mut self.comp);
            app.draw(&mut self.comp, SurfaceId(1), 0x20_4060);
        }
    }

    fn plug(&mut self, what: Hotplug) {
        {
            let mut plugs = self.plugs.lock().unwrap();
            match &what {
                Hotplug::Removed(hal) => plugs.0.retain(|o| o.hal != *hal),
                Hotplug::Added(o) | Hotplug::Changed(o) => {
                    plugs.0.retain(|old| old.hal != o.hal);
                    plugs.0.push(o.clone());
                }
            }
            plugs.1.push(what);
        }
        self.comp.rescan_outputs();
        self.draw();
    }

    /// Where the windows stand, in the order they were opened, and what they return to.
    fn frames(&self) -> Vec<(Rect, Rect, WindowState)> {
        let mut windows: Vec<_> = self.comp.state.windows.iter().collect();
        windows.sort_by_key(|w| w.id);
        let of = |w: &&ultar_compositor::state::Window| (w.frame, w.back.frame, w.state);
        windows.iter().map(of).collect()
    }

    fn area(&self, hal: u32) -> Rect {
        self.comp.state.layout.by_hal(hal).unwrap().logical_rect()
    }

    /// Every window, and what it returns to, is on the main display.
    fn all_on_main(&self) -> bool {
        let main = self.area(0);
        let on = |r: &Rect| r.intersect(&main).is_some_and(|i| i == *r);
        self.frames().iter().all(|(at, back, _)| on(at) && on(back))
    }
}

#[test]
fn the_windows_of_a_display_are_back_when_it_comes_again() {
    // on the same connector, and with its serial number on another one
    for again in [second(), output(5, "DP-3", 77, (1000, 700))] {
        let mut desk = Desk::new();
        desk.arrange();
        let before = desk.frames();
        assert_eq!(before[2].0, Rect::new(1280, 0, 1000, 700));
        desk.plug(Hotplug::Removed(1));
        assert!(desk.all_on_main(), "{:?}", desk.frames());
        desk.plug(Hotplug::Added(again));
        assert_eq!(desk.frames(), before);
        // and once more
        desk.plug(Hotplug::Removed(desk.comp.state.layout.outputs()[1].hal));
        assert!(desk.all_on_main(), "{:?}", desk.frames());
        desk.plug(Hotplug::Added(second()));
        assert_eq!(desk.frames(), before);
    }
}

#[test]
fn another_display_gets_none_of_them() {
    let mut desk = Desk::new();
    desk.arrange();
    desk.plug(Hotplug::Removed(1));
    let on_main = desk.frames();
    desk.plug(Hotplug::Added(output(1, "HDMI-2", 78, (1000, 700))));
    assert_eq!(desk.frames(), on_main);
}

#[test]
fn what_the_person_moved_meanwhile_stays_and_so_does_all_without_the_setting() {
    let mut desk = Desk::new();
    desk.arrange();
    let before = desk.frames();
    desk.plug(Hotplug::Removed(1));
    desk.put(APPS[0], Spot::Docked(Dock::Left), 0); // physical
    let moved = desk.frames()[0];
    desk.plug(Hotplug::Added(second()));
    let after = desk.frames();
    assert_eq!(after[0], moved);
    assert_eq!(after[1..], before[1..]);
    desk.comp.state.config.rules = WindowRules {
        remember_displays: false,
        ..WindowRules::default()
    };
    desk.plug(Hotplug::Removed(1));
    let on_main = desk.frames();
    desk.plug(Hotplug::Added(second()));
    assert_eq!(desk.frames(), on_main);
}

/// The main display is unplugged: the other one moves to the corner, and its windows with it.
#[test]
fn windows_go_along_with_the_display_they_stand_on() {
    let mut desk = Desk::new();
    desk.arrange();
    let from_corner = |desk: &Desk| -> Vec<_> {
        let area = desk.area(1);
        let at = |r: Rect| Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
        let frames = desk.frames();
        frames
            .iter()
            .map(|f| (at(f.0), at(f.1), f.2))
            .take(4)
            .collect()
    };
    let there = from_corner(&desk);
    desk.open("org.a.main", Spot::Full, 0);
    desk.plug(Hotplug::Removed(0));
    assert_eq!(desk.area(1).x, 0);
    assert_eq!(from_corner(&desk), there);
    assert_eq!(desk.frames()[4].0, desk.area(1), "the one of the other");
    desk.plug(Hotplug::Added(output(0, "eDP-1", 0, (1280, 800))));
    assert_eq!(from_corner(&desk), there);
    assert_eq!(desk.frames()[4].0, desk.area(0));
}

/// A mirror shows the main display: it is none of its own, and its windows come back with it.
#[test]
fn a_mirror_leaves_its_windows_to_the_main_display() {
    let mut desk = Desk::new();
    desk.arrange();
    desk.open("org.a.main", Spot::Docked(Dock::Left), 0); // physical
    let before = desk.frames();
    let mode = |desk: &mut Desk, mode| {
        desk.comp.state.layout.set_mode(mode);
        desk.comp.state.outputs_changed();
        desk.draw();
    };
    mode(&mut desk, DisplayMode::Mirror);
    assert!(desk.all_on_main(), "{:?}", desk.frames());
    mode(&mut desk, DisplayMode::Extend);
    assert_eq!(desk.frames(), before);
}

/// It comes with a scale it is suggested; the one the person chose follows a moment later.
#[test]
fn the_scale_that_follows_does_not_leave_the_windows_small() {
    let mut desk = Desk::new();
    desk.arrange();
    let before = desk.frames();
    desk.plug(Hotplug::Removed(1));
    let dense = BackendOutput {
        width_mm: 130, // (two hundred per cent)
        ..second()
    };
    desk.plug(Hotplug::Added(dense));
    assert_eq!((desk.area(1).w, desk.area(1).h), (500, 350));
    assert!(desk.frames()[0].0.w <= 500, "{:?}", desk.frames());
    let id = desk.comp.state.layout.by_hal(1).unwrap().id;
    let scale = |desk: &mut Desk, milli| {
        desk.comp.state.layout.set_scale(id, milli);
        desk.comp.state.outputs_changed();
        desk.draw();
    };
    scale(&mut desk, 1000);
    assert_eq!(desk.frames(), before);
    // later, a change of the scale is no return any more: a free window keeps its size
    desk.clock.fetch_add(10_001, Ordering::SeqCst);
    desk.draw();
    scale(&mut desk, 2000);
    let free = desk.frames()[0].0;
    assert_eq!((free.w, free.h), (before[0].0.w, before[0].0.h));
}
