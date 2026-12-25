//! Where the clipboard's entry came from (OFFEN-PLAN 6.10, board *MeshClipboard*): the
//! clipboard bridge names the paired device of its offer and the focused window learns it
//! (and a window that gets the focus later); a copy made here names none; nobody but the
//! bridge can name a device, and a name for an offer that is no longer the clipboard is
//! dropped.

mod common;

use common::*;
use ultar_compositor::config::RightsTable;
use ultar_compositor::Config;
use ultar_surface::proto::{ClipOrigin, ErrorCode, Event, Request};

const BRIDGE_UID: u32 = 833;
const TEXT: &str = "text/plain;charset=utf-8";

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

fn km_one() -> ClipOrigin {
    ClipOrigin {
        device: "KM One".into(),
        image: false,
        size: 214,
        age_s: 0,
    }
}

fn origins(events: &[Event]) -> Vec<Option<ClipOrigin>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::SelectionOrigin(o) => Some(o.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_focused_window_learns_the_device_of_another_devices_entry() {
    let mut comp = compositor(config(), &[(320, 200)]);
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 1, 0x0000ff);
    let key = comp.state.windows[0].key;
    comp.state.focus_window(key);
    app.pump(&mut comp);
    app.take();
    bridge.send(&Request::BridgeSetSelection {
        mimes: vec![TEXT.to_owned()],
    });
    bridge.send(&Request::BridgeSetOrigin(km_one()));
    bridge.pump(&mut comp);
    app.pump(&mut comp);
    let got = origins(&app.take());
    assert_eq!(got.len(), 1, "{got:?}");
    let o = got[0].clone().expect("named");
    assert_eq!((o.device.as_str(), o.size, o.image), ("KM One", 214, false));
    // a window that gets the focus later learns it with the offer, with its age
    comp.state.now += 20_000;
    let mut other = Peer::hello(&mut comp);
    other.window(&mut comp, 2, 0x00ff00);
    // (it opened behind the first one)
    let key = comp.state.windows[0].key;
    comp.state.focus_window(key);
    other.pump(&mut comp);
    let later = origins(&other.take());
    assert_eq!(later.len(), 1, "{later:?}");
    assert_eq!(later[0].as_ref().map(|o| o.age_s), Some(20));
    // the bridge takes the entry back: the window hears that no device is named any more
    bridge.send(&Request::BridgeSetSelection { mimes: Vec::new() });
    bridge.pump(&mut comp);
    other.pump(&mut comp);
    assert_eq!(origins(&other.take()), vec![None]);
}

#[test]
fn counter_check_only_the_bridge_names_a_device_and_only_for_its_own_offer() {
    let mut comp = compositor(config(), &[(320, 200)]);
    // an app cannot name a device
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 1, 0x0000ff);
    let key = comp.state.windows[0].key;
    comp.state.focus_window(key);
    app.send(&Request::BridgeSetOrigin(km_one()));
    app.pump(&mut comp);
    assert_eq!(app.error(), Some(ErrorCode::Permission));
    // the bridge names nothing while the clipboard holds no offer of its own
    let mut app = Peer::hello(&mut comp);
    app.window(&mut comp, 2, 0x0000ff);
    // the refused app may be gone with its window: the newest window is this one
    let key = comp.state.windows.last().unwrap().key;
    comp.state.focus_window(key);
    app.pump(&mut comp);
    app.take();
    let mut bridge = Peer::hello_as(&mut comp, BRIDGE_UID);
    bridge.send(&Request::BridgeSetOrigin(km_one()));
    bridge.pump(&mut comp);
    app.pump(&mut comp);
    assert!(origins(&app.take()).is_empty());
    assert_eq!(bridge.error(), None);
}
