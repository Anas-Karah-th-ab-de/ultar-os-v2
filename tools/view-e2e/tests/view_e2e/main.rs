//! The remote view between two devices, with the shipped bus rules and the real programs: the
//! laptop's viewer app asks, the desk's system dialog asks its person, who lets it see one
//! window; its picture arrives pixel for pixel, Arabic typed on the laptop's keyboard stands in
//! the desk's text field, a click presses its button, the window grows, and the shell's Stop
//! ends it. Not real here: the network between two computers, the screens and the keyboards.

mod app;
mod device;
mod display;

use app::App;
use device::{call, pair, Device};
use display::{Display, Picture, SHIFT, TAB};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh_view::{EndReason, ViewDone, ViewEvent, ViewState, ViewStop};
use ultar_compositor::keymap::Layout;
use ultar_compositor::state::Shown;
use ultar_remote::picture::Remote;
use ultar_remote::port::{BusPort, Port, PortEvent};
use ultar_surface::proto::WindowState;
use ultar_svckit::testkit::{free_port, wait_until, WAIT};

/// Longer than the desk waits for its person's answer: a session must not end with it.
const LONG: Duration = Duration::from_secs(9);
/// س ل ا م, the space bar and the key that writes لا, by their places on the keyboard.
const SALAM_LA: [u16; 6] = [31, 34, 35, 38, 57, 48];

/// What arrives for the viewer app, put together as the app does it.
struct Watch {
    port: BusPort,
    remote: Option<Remote>,
    sizes: Vec<(u32, u32)>,
    ended: Option<EndReason>,
}

impl Watch {
    fn new(device: &Device) -> Watch {
        Watch {
            port: BusPort::new(device.viewer_bus()),
            remote: None,
            sizes: Vec::new(),
            ended: None,
        }
    }

    fn look(&mut self) {
        for event in self.port.events() {
            match event {
                PortEvent::View(ViewEvent::Running { width, height }) => {
                    self.sizes.push((width, height));
                    self.remote = Remote::new(width, height);
                }
                PortEvent::View(ViewEvent::Picture { x, y, w, h, data }) => {
                    let whole = self.remote.as_mut().map(|r| r.write(x, y, w, h, &data));
                    assert_eq!(whole, Some(true), "a piece inside the picture");
                }
                PortEvent::View(ViewEvent::Ended { reason }) => self.ended = Some(reason),
                _ => {}
            }
        }
    }

    /// The picture is what the app of window `id` drew, pixel for pixel.
    fn sees(&mut self, display: &Display, id: u32) -> bool {
        self.look();
        let Some(r) = &self.remote else {
            return false;
        };
        let pixels = r.data().chunks_exact(4);
        let pixels = pixels.map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0]));
        display.content(id) == Some((r.width(), r.height(), pixels.collect()))
    }

    fn ends(&mut self) -> Option<EndReason> {
        wait_until(WAIT, || {
            self.look();
            self.ended.is_some()
        });
        self.ended.take()
    }
}

/// Where the pixels of `color` are: x, y, width, height.
fn place((width, _, pixels): &Picture, color: u32) -> Option<(f64, f64, f64, f64)> {
    let at = pixels.iter().enumerate().filter(|(_, p)| **p == color);
    let at = at.map(|(i, _)| (i as u32 % width, i as u32 / width));
    let (mut from, mut to) = ((u32::MAX, u32::MAX), (0, 0));
    for (x, y) in at {
        from = (from.0.min(x), from.1.min(y));
        to = (to.0.max(x + 1), to.1.max(y + 1));
    }
    let wide = f64::from(to.0.checked_sub(from.0)?);
    let high = f64::from(to.1.checked_sub(from.1)?);
    Some((f64::from(from.0), f64::from(from.1), wide, high))
}

/// The person at `viewer` clicks on the button of `app` in the picture its viewer shows (the
/// app's green ground says where the picture is).
fn press_the_button(viewer: &Device, source: &Device, id: u32, app: &App) {
    let before = app.seen().presses;
    let mut at = None;
    assert!(wait_until(WAIT, || {
        let Some((w, h, pixels)) = source.display.content(id) else {
            return false;
        };
        let found = place(&viewer.display.frame(), pixels[0]);
        at = found.filter(|f| (f.2 / f.3 - f64::from(w) / f64::from(h)).abs() < 0.02);
        at.is_some()
    }));
    let (x, y, w, h) = at.unwrap();
    let seen = app.seen();
    let middle = (
        seen.button.x + seen.button.w / 2.0,
        seen.button.y + seen.button.h / 2.0,
    );
    let part = |at: f32, of: f32| f64::from(at / of);
    let (px, py) = (part(middle.0, seen.size.0), part(middle.1, seen.size.1));
    viewer.display.click(x + w * px, y + h * py);
    let pressed = wait_until(WAIT, || app.seen().presses == before + 1);
    let hands = (viewer.display.pointer(), source.display.pointer());
    assert!(
        pressed,
        "picture {at:?}, pointers {hands:?}, {:?}",
        app.seen()
    );
}

fn types(viewer: &Device, app: &App, codes: &[u16], text: &str) {
    codes.iter().for_each(|c| viewer.display.press(&[], *c));
    wait_until(WAIT, || app.seen().text == text);
    assert_eq!(app.seen().text, text);
}

fn two_devices() -> (Device, Device, String) {
    let (a, b) = (free_port(), free_port());
    let desk = Device::new("Desk", (a, None), Layout::English);
    let laptop = Device::new("Laptop", (b, Some(a)), Layout::Arabic);
    desk.world.person_in_front(Some("anas"));
    let desk_id = pair(&laptop, &desk, ("Laptop", "Desk"));
    (desk, laptop, desk_id)
}

#[test]
fn one_window_is_seen_and_operated_from_the_other_device() {
    let (desk, laptop, desk_id) = two_devices();
    let app = App::open(&desk.display, "Notes");
    let mut id = None;
    assert!(wait_until(WAIT, || {
        id = desk.display.window("Notes");
        id.is_some()
    }));
    let id = id.unwrap();
    let mut watch = Watch::new(&laptop);
    let _viewer = laptop.viewer("Desk");
    desk.allows(1);
    assert!(wait_until(WAIT, || watch.sees(&desk.display, id)));
    let begun = Instant::now();
    assert_eq!(desk.display.shown(), Some(Shown::Window(id)));
    let watched = ViewState {
        watched_by: Some("Laptop".into()),
        one_window: true,
        watching: None,
    };
    assert_eq!(desk.view_state(), watched);

    // Tab walks through the app over there, not through the viewer's toolbar
    press_the_button(&laptop, &desk, id, &app);
    laptop.display.press(&[SHIFT], TAB);
    types(&laptop, &app, &SALAM_LA, "سلام لا");
    assert!(wait_until(WAIT, || watch.sees(&desk.display, id)));

    // the person at the desk makes the window larger
    let small = watch.sizes.clone();
    app.set(WindowState::Maximized);
    assert!(wait_until(WAIT, || watch.sees(&desk.display, id)
        && watch.sizes.len() > small.len()));
    press_the_button(&laptop, &desk, id, &app);

    // still there after the time the desk's person had for an answer
    std::thread::sleep(LONG.saturating_sub(begun.elapsed()));
    watch.look();
    assert_eq!(watch.ended, None);
    assert_eq!(desk.view_state(), watched);
    laptop.display.press(&[SHIFT], TAB);
    types(&laptop, &app, &SALAM_LA[..1], "سلام لاس");
    assert!(wait_until(WAIT, || watch.sees(&desk.display, id)));

    stop_and_refuse(&desk, &mut watch, &desk_id);
}

/// "Stop" at the desk ends it for both; the next question is answered with no.
fn stop_and_refuse(desk: &Device, watch: &mut Watch, desk_id: &str) {
    let stop = ViewStop::default();
    assert_eq!(call(&desk.shell, &stop).unwrap(), ViewDone { ok: true });
    assert_eq!(watch.ends(), Some(EndReason::Stopped));
    assert!(wait_until(WAIT, || desk.display.shown().is_none()));
    assert_eq!(desk.view_state(), ViewState::default());
    assert!(watch.port.start(desk_id));
    desk.refuses();
    assert_eq!(watch.ends(), Some(EndReason::Refused));
    assert_eq!(desk.display.shown(), None);
}

/// Without a choice it is the whole screen; it ends when nobody sits in front any more.
#[test]
fn the_whole_screen_until_nobody_is_in_front() {
    let (desk, laptop, desk_id) = two_devices();
    let _app = App::open(&desk.display, "Notes");
    assert!(wait_until(WAIT, || desk.display.window("Notes").is_some()));
    let mut watch = Watch::new(&laptop);
    assert!(watch.port.start(&desk_id));
    desk.allows(0);
    assert!(wait_until(WAIT, || {
        watch.look();
        watch.sizes == [(960, 640)]
    }));
    let whole = |s: Option<Shown>| matches!(s, Some(Shown::Screen(_)));
    assert!(wait_until(WAIT, || whole(desk.display.shown())));
    assert!(!desk.view_state().one_window);
    desk.world.person_in_front(None);
    assert_eq!(watch.ends(), Some(EndReason::Locked));
    assert!(wait_until(WAIT, || desk.display.shown().is_none()));
}

/// The viewer app ends without a word – it crashed, or was ended: nobody watches any more, the
/// desk shows nothing and says so, and the laptop may ask again.
#[test]
fn a_viewer_that_ends_without_a_word_ends_the_session() {
    let (desk, laptop, _) = two_devices();
    let _app = App::open(&desk.display, "Notes");
    assert!(wait_until(WAIT, || desk.display.window("Notes").is_some()));
    let whole = |s: Option<Shown>| matches!(s, Some(Shown::Screen(_)));
    for _ in 0..2 {
        let mut viewer = laptop.viewer("Desk");
        desk.allows(0);
        assert!(wait_until(WAIT, || whole(desk.display.shown())));
        let watched = || desk.view_state().watched_by.as_deref() == Some("Laptop");
        assert!(wait_until(WAIT, watched), "{:?}", desk.view_state());
        assert_eq!(laptop.view_state().watching.as_deref(), Some("Desk"));
        viewer.crash();
        assert!(wait_until(WAIT, || desk.display.shown().is_none()));
        for device in [&desk, &laptop] {
            let nobody = || device.view_state() == ViewState::default();
            assert!(wait_until(WAIT, nobody), "{:?}", device.view_state());
        }
    }
}
