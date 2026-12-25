//! The clipboard both ways between a Wayland app and a native app – text, pictures, HTML –
//! with the compositor's rules: focus and a fresh user action.

mod common;

use common::app::{op, App};
use common::native::Peer;
use common::wl::{Arg, Args};
use common::{alt_tab, mapped, person_asks, Harness};
use std::os::fd::{AsFd, OwnedFd};
use std::time::Duration;
use ultar_surface::proto::{Event, Request, CLIP_TEXT_MIME};

const BLUE: u32 = 0xFF33_66CC;
const GREEN: u32 = 0xFF22_AA44;
const T: Duration = Duration::from_secs(5);
const MIME: &str = "text/plain;charset=utf-8";
const FROM_APP: &str = "مرحبا from wayland";
const FROM_PEER: &str = "سلام from ultar";

/// The app's window (big) and the peer's (small, on top).
fn setup(name: &str) -> (Harness, App, Peer) {
    let mut h = Harness::start(name, &["sleep", "30"]);
    let mut app = App::connect(&mut h);
    app.input();
    let _win = app.window(&mut h, "Clip", (500, 360), BLUE);
    mapped(&mut h, &mut app, BLUE, 500 * 360 * 9 / 10);
    let mut peer = Peer::connect(&mut h.comp);
    peer.pump(&mut h.comp);
    person_asks(&mut h);
    peer.window(&mut h.comp, (120, 80), GREEN);
    mapped(&mut h, &mut app, GREEN, 120 * 80 / 2);
    (h, app, peer)
}

/// A click on the visible part of the app; the app copies (serial of the press) and offers
/// `types`.
fn app_copies(h: &mut Harness, app: &mut App, types: &[&str]) -> u32 {
    let spot = h.spot(BLUE).expect("part of the app window is visible");
    h.click(spot.0, spot.1);
    let ptr = app.pointer;
    assert!(app.until(h, T, |w| w.has(ptr, 3)));
    let press = Args::of(app.wl.take(ptr, 3).first().unwrap()).u();
    let source = app.wl.new_id();
    app.wl.fd_events.push((source, 1));
    app.wl.send(app.ddm, op::CREATE_SOURCE, &[Arg::U(source)]);
    for t in types {
        app.wl.send(source, op::SOURCE_OFFER, &[Arg::S(t)]);
    }
    app.wl.send(
        app.device,
        op::SET_SELECTION,
        &[Arg::U(source), Arg::U(press)],
    );
    app.roundtrip(h);
    h.pump(50);
    source
}

/// Collects the data of transfers until something came.
fn peer_reads(h: &mut Harness, peer: &mut Peer) -> String {
    let mut got = Vec::new();
    for _ in 0..200 {
        peer.pump(&mut h.comp);
        h.pump(5);
        for e in peer.events.drain(..) {
            if let Event::Data { data, .. } = e {
                got.extend_from_slice(&data);
            }
        }
        if !got.is_empty() {
            break;
        }
    }
    String::from_utf8_lossy(&got).into_owned()
}

/// Answers the peer's send requests and reads the app's pipe to its end.
fn app_reads(h: &mut Harness, peer: &mut Peer, r: &OwnedFd) -> String {
    let mut sent = false;
    let mut text = Vec::new();
    rustix::fs::fcntl_setfl(r, rustix::fs::OFlags::NONBLOCK).unwrap();
    for _ in 0..400 {
        peer.pump(&mut h.comp);
        h.pump(5);
        let events: Vec<Event> = peer.events.drain(..).collect();
        for e in events {
            if let (Event::SendRequest { transfer, .. }, false) = (e, sent) {
                let data = FROM_PEER.as_bytes().to_vec();
                peer.send(&Request::SendData {
                    transfer,
                    data,
                    last: true,
                });
                sent = true;
            }
        }
        let mut buf = [0u8; 256];
        match rustix::io::read(r, &mut buf) {
            Ok(0) if !text.is_empty() => break,
            Ok(n) => text.extend_from_slice(&buf[..n]),
            Err(_) => {}
        }
    }
    String::from_utf8_lossy(&text).into_owned()
}

#[test]
fn clipboard_both_ways() {
    let (mut h, mut app, mut peer) = setup("clip-both");

    // App → compositor → peer: Alt+Tab and a key press give the peer the
    // focus and a fresh user action.
    let source = app_copies(&mut h, &mut app, &[MIME]);
    alt_tab(&mut h);
    h.tap(30);
    peer.pump(&mut h.comp);
    let press = peer.last_serial();
    peer.send(&Request::ReadSelection {
        serial: press,
        mime: CLIP_TEXT_MIME.into(),
    });
    peer.pump(&mut h.comp);
    assert!(
        app.until(&mut h, T, |w| w.has(source, 1)),
        "the app is asked for its text"
    );
    let send = app.wl.take(source, 1);
    rustix::io::write(send[0].fd.as_ref().unwrap(), FROM_APP.as_bytes()).unwrap();
    drop(send);
    assert_eq!(peer_reads(&mut h, &mut peer), FROM_APP);

    // Peer → compositor → app (the peer's press is still fresh).
    peer.send(&Request::SetSelection {
        serial: press,
        mimes: vec![CLIP_TEXT_MIME.into()],
    });
    peer.pump(&mut h.comp);
    alt_tab(&mut h);
    h.tap(30);
    let device = app.device;
    assert!(
        app.until(&mut h, T, |w| w.has(device, 5)),
        "selection offered to the app"
    );
    let offer = Args::of(app.wl.take(device, 5).last().unwrap()).u();
    assert_ne!(offer, 0);
    let (r, w) = rustix::pipe::pipe().unwrap();
    app.wl
        .send_fd(offer, op::OFFER_RECEIVE, &[Arg::S(MIME)], Some(w.as_fd()));
    drop(w);
    app.roundtrip(&mut h);
    assert_eq!(app_reads(&mut h, &mut peer, &r), FROM_PEER);
    assert!(app.wl.error().is_none());
}

/// Answers every send request of the peer with `<type>!` and reads the pipes to their end.
fn served(h: &mut Harness, peer: &mut Peer, pipes: &[OwnedFd]) -> Vec<String> {
    let mut got = vec![Vec::new(); pipes.len()];
    let mut open = pipes.len();
    for r in pipes {
        rustix::fs::fcntl_setfl(r, rustix::fs::OFlags::NONBLOCK).unwrap();
    }
    let mut done = vec![false; pipes.len()];
    for _ in 0..400 {
        peer.pump(&mut h.comp);
        h.pump(5);
        let events: Vec<Event> = peer.events.drain(..).collect();
        for e in events {
            if let Event::SendRequest { transfer, mime } = e {
                let data = format!("{mime}!").into_bytes();
                let last = true;
                peer.send(&Request::SendData {
                    transfer,
                    data,
                    last,
                });
            }
        }
        for (i, r) in pipes.iter().enumerate() {
            if done[i] {
                continue;
            }
            let mut buf = [0u8; 256];
            match rustix::io::read(r, &mut buf) {
                Ok(0) => {
                    done[i] = true;
                    open -= 1;
                }
                Ok(n) => got[i].extend_from_slice(&buf[..n]),
                Err(_) => {}
            }
        }
        if open == 0 {
            break;
        }
    }
    assert_eq!(open, 0, "every read ends");
    got.into_iter()
        .map(|b| String::from_utf8(b).unwrap())
        .collect()
}

#[test]
fn pictures_and_html_travel_too() {
    let (mut h, mut app, mut peer) = setup("clip-types");
    // an app offers what others can read and names of its own world
    let types = ["TARGETS", "text/html", "image/png"];
    let source = app_copies(&mut h, &mut app, &types);
    alt_tab(&mut h);
    h.tap(30);
    peer.pump(&mut h.comp);
    let offered = peer.events.iter().rev().find_map(|e| match e {
        Event::SelectionOffer { mimes } => Some(mimes.clone()),
        _ => None,
    });
    let offered = offered.expect("the other app hears of the copy");
    assert_eq!(offered, ["text/html", "image/png"]);
    let serial = peer.last_serial();
    let mime = "image/png".to_owned();
    peer.send(&Request::ReadSelection { serial, mime });
    peer.pump(&mut h.comp);
    assert!(app.until(&mut h, T, |w| w.has(source, 1)));
    let send = app.wl.take(source, 1);
    assert_eq!(Args::of(&send[0]).s(), "image/png");
    rustix::io::write(send[0].fd.as_ref().unwrap(), b"PNG").unwrap();
    drop(send);
    assert_eq!(peer_reads(&mut h, &mut peer), "PNG");
}

#[test]
fn an_app_that_reads_two_types_at_once_gets_both() {
    let (mut h, mut app, mut peer) = setup("clip-two");
    let spot = h.spot(GREEN).expect("the other window is visible");
    h.click(spot.0, spot.1);
    h.tap(30);
    peer.pump(&mut h.comp);
    let serial = peer.last_serial();
    let mimes = vec![CLIP_TEXT_MIME.to_owned(), "image/png".to_owned()];
    peer.send(&Request::SetSelection { serial, mimes });
    peer.pump(&mut h.comp);
    alt_tab(&mut h);
    h.tap(30);
    let device = app.device;
    assert!(app.until(&mut h, T, |w| w.has(device, 5)));
    let offer = Args::of(app.wl.take(device, 5).last().unwrap()).u();
    // toolkits ask for several types without waiting; the third is one nobody offers
    let mut pipes = Vec::new();
    for t in ["image/png", "UTF8_STRING", "text/html"] {
        let (r, w) = rustix::pipe::pipe().unwrap();
        let args = [Arg::S(t)];
        app.wl
            .send_fd(offer, op::OFFER_RECEIVE, &args, Some(w.as_fd()));
        pipes.push(r);
    }
    app.roundtrip(&mut h);
    let got = served(&mut h, &mut peer, &pipes);
    let text = format!("{CLIP_TEXT_MIME}!");
    assert_eq!(got, ["image/png!", text.as_str(), ""]);
    assert!(h.alive() && app.wl.error().is_none());
}
