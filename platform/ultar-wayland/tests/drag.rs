//! Drag and drop inside a window of a Wayland app: the app's own source and reader, any type,
//! through the bridge; what ends it without a drop.

mod common;

use common::app::{op, App};
use common::wl::{Arg, Args};
use common::{mapped, Harness};
use std::os::fd::AsFd;
use std::time::Duration;
use ultar_hal::{InputEventKind, PointerButton};

const BLUE: u32 = 0xFF33_66CC;
const T: Duration = Duration::from_secs(5);
/// Not text: the clipboard's way through the compositor would refuse it.
const TAB: &str = "application/x-tab";
const DATA: &[u8] = b"\x00tab 3\xff";

// requests
const START_DRAG: u16 = 0;
const SOURCE_ACTIONS: u16 = 2;
const ACCEPT: u16 = 0;
const FINISH: u16 = 3;
const OFFER_ACTIONS: u16 = 4;
// events of the data device
const DATA_OFFER: u16 = 0;
const ENTER: u16 = 1;
const LEAVE: u16 = 2;
const MOTION: u16 = 3;
const DROP: u16 = 4;
// events of the source
const SEND: u16 = 1;
const CANCELLED: u16 = 2;
const DROPPED: u16 = 3;
const FINISHED: u16 = 4;
const ACTION: u16 = 5;
/// `wl_data_device_manager.dnd_action`: copy, move.
const COPY: u32 = 1;
const MOVE: u32 = 2;

struct Lab {
    h: Harness,
    app: App,
    surface: u32,
    at: (f64, f64),
}

fn lab(name: &str) -> Lab {
    let mut h = Harness::start(name, &["sleep", "30"]);
    let mut app = App::connect(&mut h);
    app.input();
    let win = app.window(&mut h, "Drag", (500, 360), BLUE);
    let b = mapped(&mut h, &mut app, BLUE, 500 * 360 * 9 / 10);
    let at = (f64::from(b.0) + 100.0, f64::from(b.1) + 100.0);
    Lab {
        h,
        app,
        surface: win.surface,
        at,
    }
}

impl Lab {
    fn primary(&mut self, pressed: bool) {
        self.h.inject(InputEventKind::PointerButton {
            button: PointerButton::Primary,
            pressed,
        });
    }

    /// Presses in the window; the serial.
    fn press(&mut self) -> u32 {
        self.h.move_to(self.at.0, self.at.1);
        self.primary(true);
        let ptr = self.app.pointer;
        assert!(self.app.until(&mut self.h, T, |w| w.has(ptr, 3)));
        self.app.wl.take(ptr, 0);
        Args::of(self.app.wl.take(ptr, 3).last().unwrap()).u()
    }

    /// A source of [`TAB`] that may be copied or moved, dragged with `serial`.
    fn drag(&mut self, serial: u32) -> u32 {
        let wl = &mut self.app.wl;
        let source = wl.new_id();
        wl.fd_events.push((source, SEND));
        wl.send(self.app.ddm, op::CREATE_SOURCE, &[Arg::U(source)]);
        wl.send(source, op::SOURCE_OFFER, &[Arg::S(TAB)]);
        wl.send(source, SOURCE_ACTIONS, &[Arg::U(COPY | MOVE)]);
        let args = [
            Arg::U(source),
            Arg::U(self.surface),
            Arg::U(0),
            Arg::U(serial),
        ];
        wl.send(self.app.device, START_DRAG, &args);
        assert!(self.app.roundtrip(&mut self.h));
        source
    }

    fn moved(&mut self, dx: f64, dy: f64) {
        self.h.move_to(self.at.0 + dx, self.at.1 + dy);
        assert!(self.app.roundtrip(&mut self.h));
    }

    fn has(&self, object: u32, event: u16) -> bool {
        self.app.wl.has(object, event)
    }

    fn wait(&mut self, object: u32, event: u16) {
        let ok = self.app.until(&mut self.h, T, |w| w.has(object, event));
        assert!(ok, "event {event} of {object}: {:?}", self.app.wl.error());
    }
}

#[test]
fn a_tab_is_dragged_within_the_window() {
    let mut l = lab("drag");
    let serial = l.press();
    let source = l.drag(serial);
    let (device, pointer) = (l.app.device, l.app.pointer);
    assert!(l.has(pointer, 1), "the pointer left for the drag");

    l.moved(20.0, 10.0);
    l.wait(device, ENTER);
    let entered = l.app.wl.take(device, ENTER);
    let mut a = Args::of(&entered[0]);
    let (enter, surface, x, _, offer) = (a.u(), a.u(), a.f(), a.f(), a.u());
    assert_eq!(surface, l.surface);
    assert!((x - 120.0).abs() < 2.0, "where the pointer is: {x}");
    assert_eq!(Args::of(&l.app.wl.take(device, DATA_OFFER)[0]).u(), offer);
    assert_eq!(Args::of(&l.app.wl.take(offer, 0)[0]).s(), TAB);

    l.app.wl.send(offer, ACCEPT, &[Arg::U(enter), Arg::S(TAB)]);
    let wanted = [Arg::U(COPY | MOVE), Arg::U(MOVE)];
    l.app.wl.send(offer, OFFER_ACTIONS, &wanted);
    l.wait(source, ACTION);
    assert_eq!(Args::of(&l.app.wl.take(source, ACTION)[0]).u(), MOVE);
    l.moved(60.0, 40.0);
    assert!(l.has(device, MOTION));

    l.primary(false);
    l.wait(device, DROP);
    assert!(l.has(source, DROPPED) && !l.has(source, CANCELLED));
    let (r, w) = rustix::pipe::pipe().unwrap();
    let args = [Arg::S(TAB)];
    l.app
        .wl
        .send_fd(offer, op::OFFER_RECEIVE, &args, Some(w.as_fd()));
    drop(w);
    l.wait(source, SEND);
    let send = l.app.wl.take(source, SEND);
    rustix::io::write(send[0].fd.as_ref().unwrap(), DATA).unwrap();
    drop(send);
    let mut buf = [0u8; 64];
    let n = rustix::io::read(&r, &mut buf).unwrap();
    assert_eq!(&buf[..n], DATA);
    l.app.wl.send(offer, FINISH, &[]);
    l.wait(source, FINISHED);

    // the pointer is the window's again
    l.moved(0.0, 0.0);
    assert!(l.has(pointer, 0));
    assert!(l.app.wl.error().is_none());
}

#[test]
fn a_drag_without_a_taker_or_with_escape_ends_without_a_drop() {
    let mut l = lab("dragoff");
    let device = l.app.device;
    // nobody accepts
    let serial = l.press();
    let source = l.drag(serial);
    l.moved(20.0, 10.0);
    l.wait(device, ENTER);
    l.primary(false);
    l.wait(source, CANCELLED);
    assert!(l.has(device, LEAVE) && !l.has(device, DROP));
    // a serial of a press that is over
    let late = l.drag(serial);
    l.wait(late, CANCELLED);
    // out of the window
    l.app.wl.take(device, LEAVE);
    let serial = l.press();
    let source = l.drag(serial);
    l.moved(20.0, 10.0);
    l.moved(-110.0, 10.0);
    l.wait(device, LEAVE);
    assert!(!l.has(source, CANCELLED), "it may come back");
    // Escape
    l.h.tap(1);
    l.wait(source, CANCELLED);
    let keyboard = l.app.keyboard;
    let pressed = l.app.wl.take(keyboard, 3).iter().any(|e| {
        let mut a = Args::of(e);
        let (_, _, code, state) = (a.u(), a.u(), a.u(), a.u());
        code == 1 && state == 1
    });
    assert!(!pressed, "this Escape is not the app's");
    l.primary(false);
    assert!(l.app.roundtrip(&mut l.h));
    assert!(!l.has(device, DROP));
    assert!(l.app.wl.error().is_none());
}
