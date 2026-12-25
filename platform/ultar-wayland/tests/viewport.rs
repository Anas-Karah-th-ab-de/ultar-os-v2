//! `wp_viewporter` through the bridge to the screen (`src/viewport.rs`, OFFEN-PLAN 2.19).

mod common;

use common::app::{op, App};
use common::wl::Arg;
use common::Harness;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);
const COLOR: u32 = 0xFF33_7799;
const GET_VIEWPORT: u16 = 1;
const SET_DESTINATION: u16 = 2;

/// About `want` pixels of the window's colour (its rounded corners are not).
fn shows(h: &mut Harness, want: usize) -> bool {
    h.pump_until(T, |h| (want * 9 / 10..=want).contains(&h.find(COLOR).0))
}

#[test]
fn a_window_is_shown_at_the_size_of_its_viewport() {
    let mut h = Harness::start("viewport", &["sleep", "30"]);
    let mut app = App::connect(&mut h);
    let registry = 2;
    let viewporter = app.bind(registry, "wp_viewporter", 1);
    let win = app.window(&mut h, "small", (100, 60), COLOR);
    assert!(shows(&mut h, 6000));
    let viewport = app.wl.new_id();
    let get = [Arg::U(viewport), Arg::U(win.surface)];
    app.wl.send(viewporter, GET_VIEWPORT, &get);
    // the size alone, without a new buffer
    let size = [Arg::I(300), Arg::I(200)];
    app.wl.send(viewport, SET_DESTINATION, &size);
    app.wl.send(win.surface, op::COMMIT, &[]);
    assert!(shows(&mut h, 60_000), "{:?}", h.find(COLOR));
    // it stays for the next picture and goes with the object
    app.paint(&win, (50, 50), COLOR);
    assert!(app.roundtrip(&mut h) && shows(&mut h, 60_000));
    app.wl.send(viewport, op::DESTROY, &[]);
    app.wl.send(win.surface, op::COMMIT, &[]);
    assert!(shows(&mut h, 2500), "{:?}", h.find(COLOR));
}

#[test]
fn a_viewport_without_a_size_or_too_large_ends_the_connection() {
    for size in [(0, 5), (-3, 4), (100_000, 100_000)] {
        let mut h = Harness::start("viewport-bad", &["sleep", "30"]);
        let mut app = App::connect(&mut h);
        let viewporter = app.bind(2, "wp_viewporter", 1);
        let win = app.window(&mut h, "bad", (40, 40), COLOR);
        let viewport = app.wl.new_id();
        let get = [Arg::U(viewport), Arg::U(win.surface)];
        app.wl.send(viewporter, GET_VIEWPORT, &get);
        let size = [Arg::I(size.0), Arg::I(size.1)];
        app.wl.send(viewport, SET_DESTINATION, &size);
        app.until(&mut h, T, |w| w.error().is_some());
        assert!(app.wl.error().is_some());
        assert!(h.alive(), "the bridge goes on");
    }
}
