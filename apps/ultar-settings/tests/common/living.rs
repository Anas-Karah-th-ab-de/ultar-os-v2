//! A device in use, for the start page, the search, the history and the problem solver:
//! Wi-Fi and cable connected, a sound card, Bluetooth, a signed-in person, the storage, seven
//! changes, every security fact proven and a release ready to install.

use super::board_world;
use ultar_bus::messages::account_local::{LocalUser, PictureInfo, UserKind};
use ultar_bus::messages::audio::{AudioState, DeviceKind};
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::net::{
    AddressMethod, Internet, LinkKind, LinkState, NetLink, NetState, Wired,
};
use ultar_bus::messages::security::{SecurityFacts, UpdateHint};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::settings_history::{HistoryEntry, Subject};
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::Drive;

/// The Wi-Fi interface with an address.
pub fn wlan() -> NetLink {
    NetLink {
        name: "wlan0".into(),
        kind: LinkKind::Wifi,
        mac: "a4:b1:c1:00:11:22".into(),
        driver: None,
        state: LinkState::Connected,
        speed_mbit: None,
        method: AddressMethod::Dhcp,
        address: Some("10.20.30.40/24".into()),
        gateway: Some("10.20.30.1".into()),
        dns: vec!["10.20.30.1".into()],
        lease_secs: None,
        ipv6: Vec::new(),
    }
}

/// Wi-Fi "Werkstatt" at 71 %, the internet reachable.
pub fn online() -> NetState {
    NetState {
        wifi_present: true,
        wifi_on: true,
        ssid: Some("Werkstatt".into()),
        signal_percent: Some(71),
        wired: None::<Wired>,
        wifi_link: Some(wlan()),
        internet: Internet::Connected,
        networks_supported: true,
        ..NetState::default()
    }
}

/// The sound card "Speakers" at 40 %.
pub fn speakers() -> AudioState {
    AudioState {
        present: true,
        volume_percent: 40,
        muted: false,
        output: DeviceKind::Speakers.into(),
        output_id: Some("spk".into()),
        has_volume: true,
    }
}

/// One change of the history (newest first: higher ids first).
pub fn change(id: u64, key: &str) -> HistoryEntry {
    HistoryEntry {
        id,
        at: 1_796_000_000 + id,
        key: key.into(),
        old: SettingValue::Flag(true),
        new: SettingValue::Flag(false),
        by: "app.settings".into(),
        subject: Subject::Setting,
    }
}

/// The world of a device in use.
pub fn living_world() -> Shared {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        w.net = Some(online());
        w.audio = Some(speakers());
        w.bluetooth = Some(BluetoothState {
            present: true,
            on: true,
            connected: 1,
            ..BluetoothState::default()
        });
        w.system.users = Some(vec![LocalUser {
            name: "anas".into(),
            uid: 1000,
            display_name: "Anas".into(),
            kind: UserKind::Administrator,
            picture: PictureInfo::Initials,
            auto_login: false,
            current: true,
            can_sign_in: true,
        }]);
        w.system.drives = Some(vec![Drive {
            own: true,
            total_bytes: 512_000_000_000,
            free_bytes: 212_000_000_000,
            ..Drive::default()
        }]);
        w.system.security.0 = (1..=7)
            .rev()
            .map(|id| change(id, "privacy.location"))
            .collect();
        w.system.security.1 = Some(SecurityFacts {
            encrypted: Some(true),
            boot_verified: Some(true),
            firewall: Some(true),
            update: Some(UpdateHint::Current),
            unsigned_allowed: Some(false),
            ssh: Some(false),
            firewall_up: Some(true),
        });
        w.system.security.2 = Some(("update.state.staged".into(), None));
    }
    world
}
