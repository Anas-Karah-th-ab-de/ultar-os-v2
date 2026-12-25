//! Names others chose – of a network, a headset, a sound card, a device of the mesh – hide nothing
//! in the settings: a mark of direction, a blank without a width and a control character are to be
//! seen in them, and a name in any script stays as it is.

mod common;

use common::*;
use ultar_bus::messages::audio::{AudioState, DeviceName, InputsReply, Output};
use ultar_bus::messages::bluetooth::{BluetoothState, Device, DeviceKind};
use ultar_bus::messages::mesh::{self, MeshState, Peer};
use ultar_bus::messages::net::{NetState, NetworkInfo, WifiSecurity};
use ultar_i18n::Lang;
use ultar_settings::service::fake::Shared;
use ultar_settings::view::mesh_cards::inbox_text;
use ultar_settings::view::place_text;
use ultar_ui::tokens::ThemeKind;

const STRANGE: &str = "Karte\u{202E}gpj\u{200B}\u{7}";
const SEEN: &str = "Karte\u{FFFD}gpj\u{FFFD}\u{FFFD}";
const PLAIN: &str = "سماعة أنس";

/// A device where everything around it is called `name`.
fn world(name: &str) -> Shared {
    let world = board_world(1, true);
    let mut peer = Peer::new("phone", name, mesh::DeviceKind::Phone);
    (peer.paired, peer.reachable) = (true, true);
    world.borrow_mut().system.mesh.state = Some(MeshState {
        enabled: true,
        id: "abcd2345efgh6789ijkl".into(),
        name: "ultar-pc".into(),
        peers: vec![peer],
    });
    networks(&world, name);
    headset_and_cards(&world, name);
    world
}

fn networks(world: &Shared, name: &str) {
    let mut w = world.borrow_mut();
    w.net = Some(NetState {
        wifi_present: true,
        wifi_on: true,
        networks_supported: true,
        ssid: Some(name.into()),
        ..living::online()
    });
    w.system.connect.networks = Some(vec![NetworkInfo {
        ssid: name.into(),
        bssid: "aa:bb:cc:dd:ee:01".into(),
        signal_percent: 70,
        frequency_mhz: 2412,
        security: WifiSecurity::Wpa2Personal,
        known: false,
        joinable: true,
        connected: false,
    }]);
    w.system.connect.known = Some(Vec::new());
}

fn headset_and_cards(world: &Shared, name: &str) {
    let mut w = world.borrow_mut();
    w.bluetooth = Some(BluetoothState {
        present: true,
        on: true,
        devices_supported: true,
        found: 1,
        devices_revision: 1,
        ..BluetoothState::default()
    });
    w.bt_devices = Some(vec![Device {
        id: "C0:BB:AA:00:00:C3/r".into(),
        name: name.into(),
        connected: false,
        battery_percent: None,
        paired: true,
        kind: DeviceKind::Other,
        rssi: Some(-60),
        le: true,
        input: false,
        audio_unsupported: false,
    }]);
    let output = |id: &str, active| Output {
        id: id.into(),
        name: DeviceName::called(name),
        active,
    };
    w.audio = Some(AudioState {
        output: DeviceName::called(name),
        output_id: Some("card0".into()),
        ..living::speakers()
    });
    w.system.connect.outputs = Some(vec![output("card0", true), output("card1", false)]);
    w.system.connect.inputs = Some(InputsReply {
        inputs: vec![output("mic0", true), output("mic1", false)],
        automatic: false,
    });
}

/// A folder the person chose in Files: for a setting, for what other devices send.
#[test]
fn a_chosen_folder_hides_nothing() {
    let tr = ultar_settings::i18n::translator(Lang::De, None);
    let place = |name: &str| format!("/data/ultar/areas/documents/{name}");
    let shown = place_text(&place("Karte\u{202E}gpj"), &[], &tr);
    assert_eq!(shown, "Dokumente › Karte\u{FFFD}gpj");
    assert_eq!(place_text(&place("صور"), &[], &tr), "Dokumente › صور");
    let shown = inbox_text("files://documents/Karte%E2%80%AEgpj", &tr);
    assert_eq!(shown, "Dokumente › Karte\u{FFFD}gpj");
}

#[test]
fn what_nobody_sees_in_a_name_is_seen_in_the_settings() {
    for (name, seen) in [(STRANGE, SEEN), (PLAIN, PLAIN)] {
        let world = world(name);
        for area in ["wifi", "bluetooth", "sound", "mesh"] {
            let size = content_size(1440.0, 900.0);
            let mut app = app(&world, Lang::De, ThemeKind::Dark, size, area);
            let tree = app.ui.a11y_tree();
            let said = tree.iter().map(|n| n.describe(app.ui.translator()));
            let said = said.collect::<Vec<_>>().join("\n");
            let hidden = said.find(['\u{202E}', '\u{200B}', '\u{7}']);
            assert!(hidden.is_none() && said.contains(seen), "{area}: {said:?}");
        }
    }
}
