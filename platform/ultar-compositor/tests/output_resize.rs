//! The screen gets another size while the session runs (OFFEN-PLAN 3.26): a computer that started
//! without a monitor draws on the kernel's stand-in of 1920x1080, and the monitor plugged in later
//! has its own size. It stays the same output; windows and panels follow.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use ultar_compositor::backend::{Backend, BackendOutput, Hotplug};
use ultar_compositor::geom::Rect as LRect;
use ultar_compositor::pixels::Image;
use ultar_compositor::{Compositor, MonotonicClock};
use ultar_hal::{HalError, InputEvent};
use ultar_surface::proto::{Event, SurfaceId, WindowState};

#[derive(Default)]
struct Shown {
    output: BackendOutput,
    changes: Vec<Hotplug>,
    /// Size of the last frame that was shown.
    frame: (u32, u32),
}

struct Screen(Arc<Mutex<Shown>>);

impl Backend for Screen {
    fn outputs(&self) -> Vec<BackendOutput> {
        vec![self.0.lock().unwrap().output.clone()]
    }
    fn present(&mut self, _: u32, frame: &Image, _: &[LRect]) -> Result<(), HalError> {
        self.0.lock().unwrap().frame = (frame.width(), frame.height());
        Ok(())
    }
    fn input_fds(&self) -> Vec<std::os::fd::BorrowedFd<'_>> {
        Vec::new()
    }
    fn read_input(&mut self) -> Vec<InputEvent> {
        Vec::new()
    }
    fn hotplug(&mut self) -> Vec<Hotplug> {
        std::mem::take(&mut self.0.lock().unwrap().changes)
    }
}

fn sized(width: u32, height: u32) -> BackendOutput {
    BackendOutput {
        name: "fb0".into(),
        width,
        height,
        refresh_millihertz: 60_000,
        ..BackendOutput::default()
    }
}

/// The kernel shows a screen of this size from now on.
fn becomes(comp: &mut Compositor, screen: &Mutex<Shown>, width: u32, height: u32) {
    {
        let mut s = screen.lock().unwrap();
        s.output = sized(width, height);
        let new = s.output.clone();
        s.changes.push(Hotplug::Changed(new));
    }
    comp.rescan_outputs();
    comp.render_now();
}

fn scene() -> (Compositor, Arc<Mutex<Shown>>, Peer) {
    let screen = Arc::new(Mutex::new(Shown {
        output: sized(1920, 1080),
        ..Shown::default()
    }));
    let clock = Box::new(MonotonicClock::default());
    let mut comp = Compositor::new(test_config(), Box::new(Screen(screen.clone())), clock);
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 1, 0x33_66_99);
    app.window(&mut comp, 2, 0x99_66_33);
    comp.render_now();
    (comp, screen, app)
}

#[test]
fn the_output_stays_the_same_one_and_the_picture_has_the_new_size() {
    let (mut comp, screen, mut app) = scene();
    let before = comp.state.layout.primary().unwrap().id;
    app.take();
    for (w, h) in [(1024, 768), (2560, 1440), (1280, 720)] {
        becomes(&mut comp, &screen, w, h);
        app.pump(&mut comp);
        let events = app.take();
        let gone = |e: &Event| matches!(e, Event::OutputRemoved { .. });
        assert!(!events.iter().any(gone), "{w}x{h}: output removed");
        let told = |e: &Event| matches!(e, Event::Output(o) if (o.id, o.width, o.height) == (before, w, h));
        assert!(events.iter().any(told), "{w}x{h}: clients not told");
        assert_eq!(comp.state.layout.outputs().len(), 1);
        assert_eq!(screen.lock().unwrap().frame, (w, h));
        let reference = comp.render_reference(before).unwrap();
        assert!(comp.frame(before).unwrap().data() == reference.data());
    }
}

#[test]
fn windows_follow_a_smaller_screen() {
    let (mut comp, screen, mut app) = scene();
    let full = comp.state.layout.primary().unwrap().logical_rect();
    comp.state.set_window_state(0, WindowState::Maximized, None);
    let far = &mut comp.state.windows[1].frame;
    (far.x, far.y) = (full.w - far.w, full.h - far.h);
    becomes(&mut comp, &screen, 1024, 768);
    app.pump(&mut comp);
    app.draw(&mut comp, SurfaceId(1), 0x33_66_99);
    let now = comp.state.layout.primary().unwrap().logical_rect();
    let maximized = comp.state.windows[0].frame;
    assert!(
        maximized.w <= now.w && maximized.h <= now.h,
        "{maximized:?}"
    );
    for w in &comp.state.windows {
        assert!(w.frame.intersect(&now).is_some(), "{:?} is lost", w.frame);
    }
}

#[test]
fn a_chosen_scale_stays_a_suggested_one_is_suggested_anew() {
    let (mut comp, screen, _app) = scene();
    let id = comp.state.layout.primary().unwrap().id;
    comp.state.layout.set_scale(id, 1500);
    becomes(&mut comp, &screen, 1024, 768);
    assert_eq!(comp.state.layout.get(id).unwrap().scale_milli, 1500);

    let (mut comp, screen, _app) = scene();
    let id = comp.state.layout.primary().unwrap().id;
    {
        // 3840 pixels on 600 mm: 163 dpi
        let mut s = screen.lock().unwrap();
        s.output = BackendOutput {
            width_mm: 600,
            height_mm: 340,
            ..sized(3840, 2160)
        };
        let new = s.output.clone();
        s.changes.push(Hotplug::Changed(new));
    }
    comp.rescan_outputs();
    assert_eq!(comp.state.layout.get(id).unwrap().scale_milli, 1750);
}
