//! The clipboard bridge (`ui.clipboard-bridge`): the mesh service is told of a
//! copy, may read text and pictures, and offers entries copied on another
//! device. A confidential selection (a password field) never leaves, and
//! nothing is read or set while the session is locked.

mod common;

use common::*;
use ultar_compositor::config::RightsTable;
use ultar_compositor::Config;
use ultar_surface::proto::{Event, Request};

const BRIDGE_UID: u32 = 833;

fn config() -> Config {
    let rights = RightsTable::parse("833 = \"ui.clipboard-bridge\"\n").unwrap();
    Config {
        lang: ultar_ui::Lang::En,
        inline_only: true,
        cursor: false,
        rights,
        ..Config::default()
    }
}

/// A focused toplevel that copies and pastes.
fn focused_app(comp: &mut ultar_compositor::Compositor) -> Peer {
    let mut app = Peer::hello(comp);
    app.window(comp, 1, 0x0000ff);
    let key = comp.state.windows[0].key;
    comp.state.focus_window(key);
    app
}

/// Supplies a fresh user-action serial to `peer` (presses a key).
fn serial(peer: &mut Peer, comp: &mut ultar_compositor::Compositor) -> u32 {
    key(comp, 47, true);
    peer.pump(comp);
    let s = peer
        .events
        .iter()
        .rev()
        .find_map(|e| match e {
            Event::Key {
                serial, state: 1, ..
            } => Some(*serial),
            _ => None,
        })
        .expect("key delivered");
    peer.take();
    s
}

fn txt(mime: &str) -> Vec<String> {
    vec![mime.to_owned()]
}

#[test]
fn without_the_right_both_requests_are_refused() {
    let mut comp = compositor(Config::default(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    bridge.send(&Request::BridgeSetSelection {
        mimes: txt("text/plain;charset=utf-8"),
    });
    bridge.pump(&mut comp);
    assert_eq!(
        bridge.error(),
        Some(ultar_surface::proto::ErrorCode::Permission)
    );

    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    bridge.pump(&mut comp);
    assert_eq!(
        bridge.error(),
        Some(ultar_surface::proto::ErrorCode::Permission)
    );
}

#[test]
fn a_bridge_reads_what_the_focused_app_copied() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = focused_app(&mut comp);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    let change = bridge.take();
    assert!(change.iter().any(|e| matches!(
        e,
        Event::SelectionChange { confidential: false, mimes } if mimes == &txt("text/plain;charset=utf-8")
    )));

    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    app.pump(&mut comp);
    let transfer = app
        .events
        .iter()
        .find_map(|e| match e {
            Event::SendRequest { transfer, .. } => Some(*transfer),
            _ => None,
        })
        .expect("source is asked");
    app.take();
    app.send(&Request::SendData {
        transfer,
        data: b"hello".to_vec(),
        last: true,
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    assert!(bridge.take().iter().any(|e| matches!(
        e,
        Event::Data { data, last: true, .. } if data == b"hello"
    )));
}

#[test]
fn a_password_is_never_offered_to_the_bridge() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = focused_app(&mut comp);
    let key = comp.state.windows[0].key;
    app.send(&Request::TextInput {
        surface: key.surface,
        enabled: true,
        purpose: 2,
    });
    app.pump(&mut comp);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    let change = bridge.take();
    assert!(change.iter().any(|e| matches!(
        e,
        Event::SelectionChange {
            confidential: true,
            ..
        }
    )));

    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    bridge.pump(&mut comp);
    assert!(bridge
        .take()
        .iter()
        .any(|e| matches!(e, Event::TransferCancelled { .. })));
}

#[test]
fn locked_sessions_give_the_bridge_nothing() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut app = focused_app(&mut comp);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    bridge.take();

    comp.state.session.locked = true;
    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    bridge.pump(&mut comp);
    assert_eq!(
        bridge.error(),
        Some(ultar_surface::proto::ErrorCode::Permission)
    );
}

#[test]
fn a_bridge_set_selection_is_offered_to_the_focused_app() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut app = focused_app(&mut comp);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    bridge.send(&Request::BridgeSetSelection {
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    assert!(app.take().iter().any(|e| matches!(
        e,
        Event::SelectionOffer { mimes } if mimes == &txt("text/plain;charset=utf-8")
    )));

    let s = serial(&mut app, &mut comp);
    app.send(&Request::ReadSelection {
        serial: s,
        mime: "text/plain;charset=utf-8".into(),
    });
    bridge.pump(&mut comp);
    let transfer = bridge
        .events
        .iter()
        .find_map(|e| match e {
            Event::SendRequest { transfer, .. } => Some(*transfer),
            _ => None,
        })
        .expect("bridge is asked for the data");
    bridge.take();
    bridge.send(&Request::SendData {
        transfer,
        data: b"remote".to_vec(),
        last: true,
    });
    app.pump(&mut comp);
    assert!(app.events.iter().any(|e| matches!(
        e,
        Event::Data { data, last: true, .. } if data == b"remote"
    )));
}

#[test]
fn a_text_entry_over_sixteen_kib_is_cancelled() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = focused_app(&mut comp);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    bridge.take();

    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    app.pump(&mut comp);
    let transfer = app
        .events
        .iter()
        .find_map(|e| match e {
            Event::SendRequest { transfer, .. } => Some(*transfer),
            _ => None,
        })
        .expect("source is asked");
    app.take();
    app.send(&Request::SendData {
        transfer,
        data: vec![b'x'; 16 * 1024 + 1],
        last: true,
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    assert!(bridge
        .take()
        .iter()
        .any(|e| matches!(e, Event::TransferCancelled { .. })));
}
#[test]
fn a_copy_on_the_lock_screen_does_not_reach_the_bridge() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut app = focused_app(&mut comp);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let s = serial(&mut app, &mut comp);
    comp.state.session.locked = true;
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("text/plain;charset=utf-8"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    assert!(!bridge
        .take()
        .iter()
        .any(|e| matches!(e, Event::SelectionChange { .. })));
}

#[test]
fn other_types_are_never_read_or_offered_by_the_bridge() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = focused_app(&mut comp);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("application/x-secret"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    bridge.take();
    bridge.send(&Request::BridgeReadSelection {
        mime: "application/x-secret".into(),
    });
    bridge.pump(&mut comp);
    assert!(bridge
        .take()
        .iter()
        .any(|e| matches!(e, Event::TransferCancelled { .. })));
    bridge.send(&Request::BridgeSetSelection {
        mimes: txt("application/x-secret"),
    });
    bridge.pump(&mut comp);
    assert_eq!(
        bridge.error(),
        Some(ultar_surface::proto::ErrorCode::Malformed)
    );
}

#[test]
fn the_bridge_cannot_read_back_its_own_offer() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    bridge.send(&Request::BridgeSetSelection {
        mimes: txt("text/plain;charset=utf-8"),
    });
    bridge.pump(&mut comp);
    bridge.take();
    bridge.send(&Request::BridgeReadSelection {
        mime: "text/plain;charset=utf-8".into(),
    });
    bridge.pump(&mut comp);
    assert!(bridge
        .take()
        .iter()
        .any(|e| matches!(e, Event::TransferCancelled { .. })));
}

/// Sends `size` bytes of a picture from the focused app to the bridge; true when it arrived whole.
fn picture_arrives(size: usize) -> bool {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = focused_app(&mut comp);
    let s = serial(&mut app, &mut comp);
    app.send(&Request::SetSelection {
        serial: s,
        mimes: txt("image/png"),
    });
    app.pump(&mut comp);
    bridge.pump(&mut comp);
    bridge.take();
    bridge.send(&Request::BridgeReadSelection {
        mime: "image/png".into(),
    });
    app.pump(&mut comp);
    let transfer = app
        .events
        .iter()
        .find_map(|e| match e {
            Event::SendRequest { transfer, .. } => Some(*transfer),
            _ => None,
        })
        .expect("source is asked");
    app.take();
    let mut sent = 0;
    let mut got = 0;
    let mut cancelled = false;
    while sent < size && !cancelled {
        let n = (size - sent).min(64 * 1024);
        sent += n;
        app.send(&Request::SendData {
            transfer,
            data: vec![7; n],
            last: sent == size,
        });
        app.pump(&mut comp);
        bridge.pump(&mut comp);
        for e in bridge.take() {
            match e {
                Event::Data { data, .. } => got += data.len(),
                Event::TransferCancelled { .. } => cancelled = true,
                _ => {}
            }
        }
        app.take();
    }
    !cancelled && got == size
}

#[test]
fn a_picture_up_to_four_mib_arrives_and_one_byte_more_is_cancelled() {
    assert!(picture_arrives(4 * 1024 * 1024));
    assert!(!picture_arrives(4 * 1024 * 1024 + 1));
}

/// The bridge is told when the session locks and unlocks, and a bridge that connects to a
/// locked session learns it at once: it holds another device's entry until the unlock
/// instead of losing it (OFFEN-PLAN 6.10).
#[test]
fn the_bridge_is_told_when_the_session_locks_and_unlocks() {
    const LOCK_UID: u32 = 5002;
    let mut config = config();
    config
        .rights
        .grant(LOCK_UID, ultar_surface::proto::Rights::LOCK_SCREEN);
    let mut comp = compositor(config, &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = Peer::hello(&mut comp);
    let mut lock = Peer::hello_as(&mut comp, LOCK_UID);
    bridge.pump(&mut comp);
    bridge.take();
    // the lock surface's first frame locks the session
    let surface = lock.window_role(&mut comp, 1, ultar_surface::proto::Role::Lock, 0x202020);
    assert!(comp.state.lock());
    assert!(comp.state.locked());
    bridge.pump(&mut comp);
    app.pump(&mut comp);
    let said = |events: &[Event]| {
        events.iter().find_map(|e| match e {
            Event::SessionLocked { locked } => Some(*locked),
            _ => None,
        })
    };
    assert_eq!(said(&bridge.take()), Some(true));
    assert_eq!(said(&app.take()), None, "an app is not told");
    // a bridge that connects now learns it right away
    let mut late = Peer::hello_as(&mut comp, BRIDGE_UID);
    late.pump(&mut comp);
    assert_eq!(said(&late.take()), Some(true));
    lock.send(&Request::Unlock { surface });
    lock.pump(&mut comp);
    assert!(!comp.state.locked());
    bridge.pump(&mut comp);
    assert_eq!(said(&bridge.take()), Some(false));
    // connecting to an unlocked session says nothing
    let mut fresh = Peer::hello_as(&mut comp, BRIDGE_UID);
    fresh.pump(&mut comp);
    assert_eq!(said(&fresh.take()), None);
}
