//! Drag and drop of a Wayland app through the bridge: within a window and between two of its
//! windows (the app's own source and reader, any type), to another app and from one; what ends
//! it without a drop.

mod common;

use common::app::{op, App};
use common::native::Peer;
use common::wl::{Arg, Args};
use common::{mapped, person_asks, Harness};
use std::os::fd::{AsFd, OwnedFd};
use std::time::Duration;
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::{DragEvent, Event, Request, TransferId, CLIP_TEXT_MIME};

const BLUE: u32 = 0xFF33_66CC;
const GREEN: u32 = 0xFF22_AA44;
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
const TARGET: u16 = 0;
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
        self.drag_types(serial, &[TAB], COPY | MOVE)
    }

    fn drag_types(&mut self, serial: u32, types: &[&str], actions: u32) -> u32 {
        let wl = &mut self.app.wl;
        let source = wl.new_id();
        wl.fd_events.push((source, SEND));
        wl.send(self.app.ddm, op::CREATE_SOURCE, &[Arg::U(source)]);
        for t in types {
            wl.send(source, op::SOURCE_OFFER, &[Arg::S(t)]);
        }
        wl.send(source, SOURCE_ACTIONS, &[Arg::U(actions)]);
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

    // the drag is over the window it starts in from the beginning
    l.wait(device, ENTER);
    let entered = l.app.wl.take(device, ENTER);
    let mut a = Args::of(&entered[0]);
    let (enter, surface, x, _, offer) = (a.u(), a.u(), a.f(), a.f(), a.u());
    assert_eq!(surface, l.surface);
    assert!((x - 100.0).abs() < 2.0, "where the pointer is: {x}");
    assert_eq!(Args::of(&l.app.wl.take(device, DATA_OFFER)[0]).u(), offer);
    assert_eq!(Args::of(&l.app.wl.take(offer, 0)[0]).s(), TAB);

    l.app.wl.send(offer, ACCEPT, &[Arg::U(enter), Arg::S(TAB)]);
    let wanted = [Arg::U(COPY | MOVE), Arg::U(MOVE)];
    l.app.wl.send(offer, OFFER_ACTIONS, &wanted);
    l.wait(source, ACTION);
    assert_eq!(Args::of(&l.app.wl.take(source, ACTION)[0]).u(), MOVE);
    l.moved(60.0, 40.0);
    l.wait(device, MOTION);
    let moved = l.app.wl.take(device, MOTION);
    let mut a = Args::of(moved.last().unwrap());
    let (_, x) = (a.u(), a.f());
    assert!((x - 160.0).abs() < 2.0, "where the pointer is: {x}");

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

/// Puts the windows beside each other; the middle of each, in the order they opened.
fn beside(h: &mut Harness) -> Vec<(f64, f64)> {
    let place = |(n, w): (usize, &mut ultar_compositor::state::Window)| {
        w.frame.x = 20 + 620 * n as i32;
        w.frame.y = 60;
        let c = w.content();
        (f64::from(c.x + c.w / 2), f64::from(c.y + c.h / 2))
    };
    h.comp
        .state
        .windows
        .iter_mut()
        .enumerate()
        .map(place)
        .collect()
}

/// The app's window and beside it one of another app; the middle of that one.
fn with_peer(name: &str) -> (Lab, Peer, (f64, f64)) {
    let mut l = lab(name);
    let mut peer = Peer::connect(&mut l.h.comp);
    peer.pump(&mut l.h.comp);
    person_asks(&mut l.h);
    peer.window(&mut l.h.comp, (400, 300), GREEN);
    let at = beside(&mut l.h);
    l.at = at[0];
    peer.events.clear();
    (l, peer, at[1])
}

fn drags(peer: &mut Peer, l: &mut Lab) -> Vec<DragEvent> {
    assert!(l.app.roundtrip(&mut l.h));
    peer.pump(&mut l.h.comp);
    let only = |e: &Event| match e {
        Event::Drag(d) => Some(d.clone()),
        _ => None,
    };
    peer.events.iter().filter_map(only).collect()
}

/// The transfer the peer is asked to serve, and the type.
fn asked(peer: &Peer) -> Option<(TransferId, String)> {
    peer.events.iter().find_map(|e| match e {
        Event::SendRequest { transfer, mime } => Some((*transfer, mime.clone())),
        _ => None,
    })
}

fn received(l: &mut Lab, r: &OwnedFd) -> Vec<u8> {
    rustix::fs::fcntl_setfl(r, rustix::fs::OFlags::NONBLOCK).unwrap();
    let (mut all, mut buf) = (Vec::new(), [0u8; 256]);
    for _ in 0..400 {
        l.h.pump(5);
        match rustix::io::read(r, &mut buf) {
            Ok(0) => break,
            Ok(n) => all.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
    }
    all
}

#[test]
fn text_of_the_app_is_dropped_on_another_app() {
    let (mut l, mut peer, there) = with_peer("dragout");
    let serial = l.press();
    // the app's own names, one of them private
    let source = l.drag_types(serial, &["UTF8_STRING", TAB], COPY | MOVE);
    // (it runs once the own window hears of it)
    l.wait(l.app.device, ENTER);
    l.h.move_to(there.0, there.1);
    let heard = drags(&mut peer, &mut l);
    let Some(DragEvent::Enter { surface, mimes, .. }) = heard.first().cloned() else {
        panic!("the other window hears of it: {heard:?}");
    };
    assert_eq!(mimes, [CLIP_TEXT_MIME, TAB]);
    l.wait(l.app.device, LEAVE);
    let accept = true;
    peer.send(&Request::AcceptDrag { surface, accept });
    peer.pump(&mut l.h.comp);
    l.wait(source, TARGET);
    let target = l.app.wl.take(source, TARGET);
    assert_eq!(Args::of(target.last().unwrap()).s(), "UTF8_STRING");
    l.wait(source, ACTION);
    let action = l.app.wl.take(source, ACTION);
    assert_eq!(
        Args::of(action.last().unwrap()).u(),
        COPY,
        "a copy, no move"
    );

    l.primary(false);
    l.wait(source, DROPPED);
    peer.pump(&mut l.h.comp);
    let offered = |e: &Event| matches!(e, Event::DropOffer { .. });
    assert!(peer.events.iter().any(offered));
    let mime = CLIP_TEXT_MIME.to_owned();
    peer.send(&Request::ReadDrop { mime });
    peer.pump(&mut l.h.comp);
    l.wait(source, SEND);
    let send = l.app.wl.take(source, SEND);
    assert_eq!(Args::of(&send[0]).s(), "UTF8_STRING", "the app's own name");
    rustix::io::write(send[0].fd.as_ref().unwrap(), "سلام".as_bytes()).unwrap();
    drop(send);
    l.wait(source, FINISHED);
    peer.pump(&mut l.h.comp);
    let data = peer.events.iter().find_map(|e| match e {
        Event::Data { data, .. } => Some(data.clone()),
        _ => None,
    });
    assert_eq!(data.as_deref(), Some("سلام".as_bytes()));
    assert!(!l.has(source, CANCELLED) && l.app.wl.error().is_none());
}

#[test]
fn what_may_only_be_moved_is_for_no_other_app() {
    let (mut l, mut peer, there) = with_peer("dragmove");
    let serial = l.press();
    let source = l.drag_types(serial, &["text/plain", TAB], MOVE);
    l.h.move_to(there.0, there.1);
    let heard = drags(&mut peer, &mut l);
    let types = heard.iter().find_map(|d| match d {
        DragEvent::Enter { mimes, .. } => Some(mimes.clone()),
        _ => None,
    });
    let types = types.expect("something is over it");
    assert!(
        !types.iter().any(|t| t == CLIP_TEXT_MIME || t == TAB),
        "{types:?}"
    );
    // even if it takes that, there is nothing to read
    l.primary(false);
    peer.pump(&mut l.h.comp);
    let mime = types[0].clone();
    peer.send(&Request::ReadDrop { mime });
    peer.pump(&mut l.h.comp);
    assert!(l.app.roundtrip(&mut l.h));
    l.h.pump(50);
    peer.pump(&mut l.h.comp);
    let empty = |e: &Event| matches!(e, Event::Data { data, last: true, .. } if data.is_empty());
    assert!(peer.events.iter().any(empty), "{:?}", peer.events);
    assert!(!l.has(source, SEND));
}

/// The other app drags text over the window of this one; the offer the app got.
fn peer_drags(l: &mut Lab, peer: &mut Peer, there: (f64, f64)) -> (u32, u32) {
    l.h.move_to(there.0, there.1);
    l.primary(true);
    peer.pump(&mut l.h.comp);
    let serial = peer.last_serial();
    let mimes = vec![CLIP_TEXT_MIME.to_owned(), "image/png".to_owned()];
    peer.send(&Request::StartDrag { serial, mimes });
    peer.pump(&mut l.h.comp);
    l.moved(0.0, 0.0);
    let device = l.app.device;
    l.wait(device, ENTER);
    let entered = l.app.wl.take(device, ENTER);
    let mut a = Args::of(&entered[0]);
    let (enter, _, _, _, offer) = (a.u(), a.u(), a.f(), a.f(), a.u());
    let types = l.app.wl.take(offer, 0);
    let types: Vec<String> = types.iter().map(|e| Args::of(e).s()).collect();
    for name in ["text/plain", "UTF8_STRING", "image/png"] {
        assert!(types.iter().any(|t| t == name), "{name} in {types:?}");
    }
    (enter, offer)
}

#[test]
fn text_of_another_app_is_dropped_on_the_app() {
    let (mut l, mut peer, there) = with_peer("dragin");
    let (enter, offer) = peer_drags(&mut l, &mut peer, there);
    let first = |d: &Vec<DragEvent>| d.iter().any(|d| *d == DragEvent::Taken { taken: true });
    assert!(
        !first(&drags(&mut peer, &mut l)),
        "the app said nothing yet"
    );
    let args = [Arg::U(enter), Arg::S("text/plain")];
    l.app.wl.send(offer, ACCEPT, &args);
    let wanted = [Arg::U(COPY), Arg::U(COPY)];
    l.app.wl.send(offer, OFFER_ACTIONS, &wanted);
    // toolkits read before the drop: the data comes with it, not earlier
    let (r, w) = rustix::pipe::pipe().unwrap();
    let args = [Arg::S("text/plain")];
    l.app
        .wl
        .send_fd(offer, op::OFFER_RECEIVE, &args, Some(w.as_fd()));
    drop(w);
    assert!(first(&drags(&mut peer, &mut l)), "it takes the text");
    assert_eq!(asked(&peer), None, "no data before the person lets go");

    l.primary(false);
    let device = l.app.device;
    l.wait(device, DROP);
    peer.pump(&mut l.h.comp);
    let (transfer, mime) = asked(&peer).expect("the data is asked for");
    assert_eq!(mime, CLIP_TEXT_MIME);
    let named = DragEvent::Read { transfer };
    assert!(peer.events.contains(&Event::Drag(named)));
    let data = "سلام from ultar".as_bytes().to_vec();
    peer.send(&Request::SendData {
        transfer,
        data: data.clone(),
        last: true,
    });
    peer.pump(&mut l.h.comp);
    assert_eq!(received(&mut l, &r), data);
    l.app.wl.send(offer, FINISH, &[]);
    assert!(l.app.roundtrip(&mut l.h));
    assert!(l.app.wl.error().is_none() && l.h.alive());
}

#[test]
fn an_app_that_takes_nothing_gets_nothing() {
    let (mut l, mut peer, there) = with_peer("dragno");
    let (enter, offer) = peer_drags(&mut l, &mut peer, there);
    // a type nobody offers is no yes
    let args = [Arg::U(enter), Arg::S("text/html")];
    l.app.wl.send(offer, ACCEPT, &args);
    let args = [Arg::S("text/plain")];
    let (r, w) = rustix::pipe::pipe().unwrap();
    l.app
        .wl
        .send_fd(offer, op::OFFER_RECEIVE, &args, Some(w.as_fd()));
    drop(w);
    assert!(l.app.roundtrip(&mut l.h));
    l.primary(false);
    let heard = drags(&mut peer, &mut l);
    assert!(heard.contains(&DragEvent::Ended { dropped: false }));
    assert_eq!(asked(&peer), None);
    let device = l.app.device;
    assert!(l.has(device, LEAVE) && !l.has(device, DROP));
    assert_eq!(received(&mut l, &r), b"", "the pipe is closed, empty");
}

#[test]
fn a_tab_is_dragged_from_one_window_of_the_app_to_the_other() {
    let mut l = lab("drag2");
    let first = l.surface;
    let second = l.app.window(&mut l.h, "Second", (400, 300), GREEN).surface;
    mapped(&mut l.h, &mut l.app, GREEN, 400 * 300 / 2);
    let at = beside(&mut l.h);
    l.at = at[0];
    let serial = l.press();
    let source = l.drag(serial);
    let device = l.app.device;
    l.wait(device, ENTER);
    let entered = l.app.wl.take(device, ENTER);
    let mut a = Args::of(&entered[0]);
    assert_eq!((a.u() > 0, a.u()), (true, first));
    l.h.move_to(at[1].0, at[1].1);
    l.wait(device, ENTER);
    let entered = l.app.wl.take(device, ENTER);
    let mut a = Args::of(&entered[0]);
    let (enter, surface, _, _, offer) = (a.u(), a.u(), a.f(), a.f(), a.u());
    assert_eq!(surface, second);
    l.wait(device, LEAVE);
    l.app.wl.send(offer, ACCEPT, &[Arg::U(enter), Arg::S(TAB)]);
    let wanted = [Arg::U(COPY | MOVE), Arg::U(MOVE)];
    l.app.wl.send(offer, OFFER_ACTIONS, &wanted);
    l.wait(source, ACTION);
    // (the compositor hears of it from the bridge, a person lets go later)
    l.h.pump(100);
    l.primary(false);
    l.wait(device, DROP);
    assert!(l.has(source, DROPPED));
    let (r, w) = rustix::pipe::pipe().unwrap();
    l.app
        .wl
        .send_fd(offer, op::OFFER_RECEIVE, &[Arg::S(TAB)], Some(w.as_fd()));
    drop(w);
    l.wait(source, SEND);
    let send = l.app.wl.take(source, SEND);
    rustix::io::write(send[0].fd.as_ref().unwrap(), DATA).unwrap();
    drop(send);
    assert_eq!(received(&mut l, &r), DATA);
    l.app.wl.send(offer, FINISH, &[]);
    l.wait(source, FINISHED);
    assert!(l.app.wl.error().is_none());
}
