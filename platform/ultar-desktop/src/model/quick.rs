//! The quick settings: which tiles exist, their state and whether they can be used now.
//!
//! A tile appears only with its capability (DESKTOP-SPEC §5.1, UI-UMBAU B10): its service
//! reports it, or the device's capabilities name its hardware. Hardware that is there while
//! its service is not running keeps its tile with that clear hint as the state line; a tile
//! without either is not shown – never a tile without effect.

pub use super::media::RemovableMedia;
use super::services::Services;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::net::NetState;
use ultar_ui::icon::IconId;

/// The tiles of the board (order of the board: two columns, row by row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileId {
    /// Wi-Fi on/off (+ network list).
    Wifi,
    /// Wired network (state only, opens Settings > Network).
    Wired,
    /// Bluetooth on/off (+ device list).
    Bluetooth,
    /// Airplane mode.
    Airplane,
    /// VPN (+ connection list).
    Vpn,
    /// Night light.
    NightLight,
    /// Dark theme.
    Dark,
    /// Do not disturb.
    Dnd,
    /// Power mode (+ list of the three modes).
    PowerMode,
    /// Mesh (component).
    Mesh,
}

impl TileId {
    /// All tiles in board order.
    pub const ALL: [TileId; 10] = [
        TileId::Wifi,
        TileId::Wired,
        TileId::Bluetooth,
        TileId::Airplane,
        TileId::Vpn,
        TileId::NightLight,
        TileId::Dark,
        TileId::Dnd,
        TileId::PowerMode,
        TileId::Mesh,
    ];

    /// Icon (ICONS.md).
    pub fn icon(self) -> IconId {
        match self {
            TileId::Wifi => IconId::Wifi,
            TileId::Wired => IconId::Cable,
            TileId::Bluetooth => IconId::Bluetooth,
            TileId::Airplane => IconId::Plane,
            TileId::Vpn => IconId::Vpn,
            TileId::NightLight => IconId::Moon,
            TileId::Dark => IconId::Contrast,
            TileId::Dnd => IconId::BellOff,
            TileId::PowerMode => IconId::Battery,
            TileId::Mesh => IconId::Mesh,
        }
    }

    /// Catalog key of the name.
    pub fn name_key(self) -> &'static str {
        match self {
            TileId::Wifi => "desk.qs.wifi",
            TileId::Wired => "desk.qs.wired",
            TileId::Bluetooth => "desk.qs.bluetooth",
            TileId::Airplane => "desk.qs.airplane",
            TileId::Vpn => "desk.qs.vpn",
            TileId::NightLight => "desk.qs.night",
            TileId::Dark => "desk.qs.dark",
            TileId::Dnd => "desk.qs.dnd",
            TileId::PowerMode => "desk.qs.power_mode",
            TileId::Mesh => "desk.qs.mesh",
        }
    }

    /// The tile has a "choose" part (a list inside the sheet).
    pub fn has_list(self) -> bool {
        matches!(
            self,
            TileId::Wifi | TileId::Bluetooth | TileId::Vpn | TileId::PowerMode | TileId::Mesh
        )
    }

    /// The area of the Settings app where this tile's part of the system is set up
    /// (`settings://<area>`): where a tile goes whose service cannot switch it now.
    pub fn settings_area(self) -> &'static str {
        match self {
            TileId::Wifi => "wifi",
            TileId::Wired | TileId::Airplane | TileId::Vpn => "network",
            TileId::Bluetooth => "bluetooth",
            TileId::NightLight => "displays",
            TileId::Dark => "appearance",
            TileId::Dnd => "notifications",
            TileId::PowerMode => "power",
            TileId::Mesh => "mesh",
        }
    }

    /// Settings key the tile switches (the tiles that work through `settingsd`).
    pub fn setting(self) -> Option<&'static str> {
        match self {
            TileId::NightLight => Some("display.night_light.enabled"),
            TileId::Dark => Some(ultar_look::keys::THEME),
            TileId::Dnd => Some("notifications.do_not_disturb"),
            TileId::PowerMode => Some("power.mode"),
            _ => None,
        }
    }
}

/// The three power modes (`power.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PowerMode {
    /// Performance.
    Performance,
    /// Balanced.
    #[default]
    Balanced,
    /// Saver.
    Saver,
}

impl PowerMode {
    /// All, in the order the tile steps through them.
    pub const ALL: [PowerMode; 3] = [
        PowerMode::Performance,
        PowerMode::Balanced,
        PowerMode::Saver,
    ];

    /// Value of `power.mode`.
    pub fn word(self) -> &'static str {
        match self {
            PowerMode::Performance => "performance",
            PowerMode::Balanced => "balanced",
            PowerMode::Saver => "saver",
        }
    }

    /// From the setting's value.
    pub fn parse(word: &str) -> Option<PowerMode> {
        PowerMode::ALL.into_iter().find(|m| m.word() == word)
    }

    /// The next mode of the tile.
    pub fn next(self) -> PowerMode {
        match self {
            PowerMode::Performance => PowerMode::Balanced,
            PowerMode::Balanced => PowerMode::Saver,
            PowerMode::Saver => PowerMode::Performance,
        }
    }
}

/// Whether a tile can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avail {
    /// It works.
    Ready,
    /// Shown disabled: the catalog key of the reason is the state line.
    Disabled(&'static str),
}

/// What the shell knows about the device and the services.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Presence {
    /// The settings service answers.
    pub settings: bool,
    /// Wi-Fi hardware: `Some(false)` = known to be absent.
    pub wifi: Option<bool>,
    /// Bluetooth hardware.
    pub bluetooth: Option<bool>,
    /// The Mesh component is installed.
    pub mesh: bool,
    /// The network service has a bus contract (not yet in this release).
    pub net_service: bool,
    /// The audio service has a bus contract (not yet in this release).
    pub audio_service: bool,
    /// The app launcher answers.
    pub launcher: bool,
    /// The shell is on the bus (calls without a state topic, such as the screenshot, are
    /// tried; a failure says so).
    pub bus: bool,
}

/// Values of the settings-backed tiles and sliders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QuickValues {
    /// Night light on.
    pub night: bool,
    /// Dark theme.
    pub dark: bool,
    /// Do not disturb.
    pub dnd: bool,
    /// Power mode.
    pub power: PowerMode,
    /// Brightness 0–100 of the main display, if its setting is known.
    pub brightness: Option<u8>,
    /// Battery percent and charging, if the device has one and reports it.
    pub battery: Option<(u8, bool)>,
    /// The profile in effect saves (`power.state`), by choice or by itself.
    pub saving: bool,
    /// accessibility.high_contrast: the high-contrast palette on every surface of the shell.
    pub high_contrast: bool,
    /// accessibility.large_text: text 1.25 times larger on every surface of the shell.
    pub large_text: bool,
    /// accessibility.reduce_motion: nothing of the shell moves on its own.
    pub reduce_motion: bool,
    /// accessibility.double_click_ms: two clicks of a double click this far apart, if the
    /// setting is known (the windows keep the toolkit's 400 ms until then).
    pub double_click_ms: Option<u16>,
    /// accessibility.show_in_bar: the accessibility button stays in the quick settings.
    pub show_in_bar: bool,
    /// apps.removable_media: what a newly plugged-in drive does.
    pub removable_media: RemovableMedia,
}

impl QuickValues {
    /// The device saves by itself at a low battery (`power.auto_saver.*`); the person chose
    /// another mode.
    pub fn saves_itself(&self) -> bool {
        self.saving && self.power != PowerMode::Saver
    }
}

/// One tile as shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tile {
    /// Which.
    pub id: TileId,
    /// On.
    pub on: bool,
    /// Catalog key of the state line.
    pub detail: &'static str,
    /// Usable now.
    pub avail: Avail,
}

fn service_tile(id: TileId, presence: &Presence, svc: &Services) -> Option<Tile> {
    let hardware = match id {
        TileId::Wifi => presence.wifi,
        TileId::Bluetooth => presence.bluetooth,
        TileId::Mesh => Some(presence.mesh),
        _ => None,
    };
    if hardware == Some(false) {
        return None;
    }
    match id {
        TileId::Wired => return Some(wired_tile(presence, svc)),
        TileId::Wifi | TileId::Airplane => {
            if let Some(net) = &svc.net {
                return radio_tile(id, net).map(|t| wifi_line(t, svc));
            }
        }
        TileId::Vpn => {
            if let Some(vpn) = &svc.vpn {
                return vpn_tile(vpn);
            }
        }
        TileId::Bluetooth => {
            if let Some(bt) = &svc.bluetooth {
                return bluetooth_tile(bt, svc.net.as_ref().is_some_and(|n| n.airplane));
            }
        }
        TileId::Mesh => {
            if let Some(mesh) = &svc.mesh.state {
                return Some(switch_tile(id, mesh.enabled, Avail::Ready));
            }
        }
        _ => {}
    }
    // No service on the bus: only hardware the device's capabilities name keeps its tile,
    // with the clear hint that its service is not running (VPN, airplane mode: none).
    (hardware == Some(true)).then_some(Tile {
        id,
        on: false,
        detail: "desk.reason.service_down",
        avail: Avail::Disabled("desk.reason.service_down"),
    })
}

/// Wi-Fi radio and airplane mode from `net.state`; an absent radio hides its tile.
fn radio_tile(id: TileId, net: &NetState) -> Option<Tile> {
    let (on, avail) = if id == TileId::Airplane {
        if !net.airplane_possible {
            return None;
        }
        (net.airplane, Avail::Ready)
    } else {
        if !net.wifi_present {
            return None;
        }
        let avail = if net.wifi_switch_off {
            Avail::Disabled("desk.reason.radio_switch")
        } else if net.airplane {
            Avail::Disabled("desk.reason.airplane")
        } else {
            Avail::Ready
        };
        (net.wifi_on, avail)
    };
    Some(switch_tile(id, on, avail))
}

/// The Wi-Fi tile's line while the radio is on: what `net.wifi` says (the connected
/// network's name is data: [`tile_data`]).
fn wifi_line(mut tile: Tile, svc: &Services) -> Tile {
    let phase = svc.wifi.link.as_ref().map(|l| l.phase);
    if tile.id == TileId::Wifi && tile.on && tile.avail == Avail::Ready {
        if let Some(key) = phase.and_then(super::wifi::phase_key) {
            tile.detail = key;
        }
    }
    tile
}

/// The VPN from `vpn.state`: on while it is switched on, also one that could not start; disabled without the right; not
/// shown without TUN in the kernel (no capability).
fn vpn_tile(vpn: &ultar_bus::messages::vpn::VpnState) -> Option<Tile> {
    use ultar_bus::messages::vpn::VpnUnavailable;
    if !vpn.available && vpn.unavailable == Some(VpnUnavailable::NoTun) {
        return None;
    }
    let reason = super::wifi::vpn_reason(vpn);
    Some(Tile {
        id: TileId::Vpn,
        on: super::wifi::vpn_on(vpn),
        detail: reason.unwrap_or_else(|| super::wifi::vpn_key(vpn)),
        avail: reason.map_or(Avail::Ready, Avail::Disabled),
    })
}

/// The short form of a tile's reason for its state line (the full one is its tooltip).
pub fn short_reason(reason: &str) -> &'static str {
    match reason {
        "desk.reason.service_down" => "desk.reason.short.service_down",
        "desk.reason.no_settings" => "desk.reason.short.no_settings",
        "desk.reason.no_launcher" => "desk.reason.short.no_launcher",
        "desk.reason.radio_switch" => "desk.reason.short.radio_switch",
        "desk.reason.airplane" => "desk.reason.short.airplane",
        "desk.reason.vpn_no_right" => "desk.reason.short.no_right",
        _ => "desk.reason.short",
    }
}

/// A tile's line that is data, not text of the catalog: the connected Wi-Fi network
/// (board: "KM-Office"), the VPN connection in use.
pub fn tile_data(tile: &Tile, svc: &Services) -> Option<String> {
    if tile.avail != Avail::Ready || !tile.on {
        return None;
    }
    match tile.id {
        TileId::Wifi => super::wifi::connected_ssid(svc.wifi.link.as_ref()),
        // (one that could not start says that, not its name)
        TileId::Vpn => (svc.vpn.as_ref())
            .filter(|v| v.status != ultar_bus::messages::vpn::VpnStatus::Failed)
            .and_then(|v| v.active.clone()),
        _ => None,
    }
}

/// The Bluetooth radio from `bluetooth.state`.
fn bluetooth_tile(bt: &BluetoothState, airplane: bool) -> Option<Tile> {
    if !bt.present {
        return None;
    }
    let avail = if bt.switch_off {
        Avail::Disabled("desk.reason.radio_switch")
    } else if airplane {
        Avail::Disabled("desk.reason.airplane")
    } else {
        Avail::Ready
    };
    Some(switch_tile(TileId::Bluetooth, bt.on, avail))
}

fn switch_tile(id: TileId, on: bool, avail: Avail) -> Tile {
    let detail = match avail {
        Avail::Disabled(reason) => reason,
        Avail::Ready if on => "desk.state.on",
        Avail::Ready => "desk.state.off",
    };
    Tile {
        id,
        on,
        detail,
        avail,
    }
}

/// Whether the list part of a tile works: Wi-Fi networks need a Wi-Fi device the service
/// drives (`networks_supported`), Bluetooth devices the host stack (`devices_supported`);
/// the others follow their tile.
pub fn list_reason(id: TileId, svc: &Services) -> Option<&'static str> {
    let supported = match id {
        TileId::Wifi if svc.net.as_ref().is_some_and(|n| !n.wifi_on) => {
            return Some("desk.reason.wifi_off")
        }
        TileId::Wifi => svc.net.as_ref().is_some_and(|n| n.networks_supported),
        TileId::Bluetooth => svc.bluetooth.as_ref().is_some_and(|b| b.devices_supported),
        _ => return None,
    };
    let reason = match id {
        TileId::Wifi => "desk.reason.no_wifi_device",
        _ => "desk.reason.no_bt_device",
    };
    (!supported).then_some(reason)
}

/// qs.wired is no switch: it opens Settings > Network, which needs only the launcher. Its
/// state line says that until the network service reports the cable (`net.state`).
fn wired_tile(presence: &Presence, svc: &Services) -> Tile {
    let cable = svc.net.as_ref().is_some_and(|n| n.wired.is_some());
    let (detail, avail) = if presence.launcher {
        let detail = if cable {
            "desk.qs.wired.connected"
        } else {
            "desk.qs.wired.open"
        };
        (detail, Avail::Ready)
    } else {
        (
            "desk.reason.no_launcher",
            Avail::Disabled("desk.reason.no_launcher"),
        )
    };
    Tile {
        id: TileId::Wired,
        on: cable,
        detail,
        avail,
    }
}

fn setting_tile(id: TileId, presence: &Presence, v: &QuickValues) -> Tile {
    let on = match id {
        TileId::NightLight => v.night,
        TileId::Dark => v.dark,
        TileId::Dnd => v.dnd,
        _ => true,
    };
    let detail = match (id, on) {
        (TileId::PowerMode, _) if v.saves_itself() => "desk.power.saves_itself",
        (TileId::PowerMode, _) => match v.power {
            PowerMode::Performance => "desk.power.performance",
            PowerMode::Balanced => "desk.power.balanced",
            PowerMode::Saver => "desk.power.saver",
        },
        (_, true) => "desk.state.on",
        (_, false) => "desk.state.off",
    };
    if !presence.settings {
        return Tile {
            id,
            on: false,
            detail: "desk.reason.no_settings",
            avail: Avail::Disabled("desk.reason.no_settings"),
        };
    }
    Tile {
        id,
        on,
        detail,
        avail: Avail::Ready,
    }
}

/// One tile as [`tiles`] shows it (`None`: its hardware is absent).
pub fn tile_of(
    id: TileId,
    presence: &Presence,
    values: &QuickValues,
    svc: &Services,
) -> Option<Tile> {
    match id.setting() {
        Some(_) => Some(setting_tile(id, presence, values)),
        None => service_tile(id, presence, svc),
    }
}

/// The tiles shown, in board order.
pub fn tiles(presence: &Presence, values: &QuickValues, svc: &Services) -> Vec<Tile> {
    TileId::ALL
        .into_iter()
        .filter_map(|id| match id.setting() {
            Some(_) => Some(setting_tile(id, presence, values)),
            None => service_tile(id, presence, svc),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_follow_hardware_services_and_settings() {
        let p = Presence {
            settings: true,
            ..Presence::default()
        };
        let v = QuickValues {
            dark: true,
            ..QuickValues::default()
        };
        let none = Services::default();
        let all = tiles(&p, &v, &none);
        let ids: Vec<TileId> = all.iter().map(|t| t.id).collect();
        // No service and no known hardware: Wi-Fi, Bluetooth, airplane mode, VPN and Mesh
        // have no capability here and are not shown (B10).
        assert_eq!(
            ids,
            [
                TileId::Wired,
                TileId::NightLight,
                TileId::Dark,
                TileId::Dnd,
                TileId::PowerMode
            ]
        );
        let dark = all.iter().find(|t| t.id == TileId::Dark).unwrap();
        assert!(dark.on && dark.avail == Avail::Ready);
        // Wi-Fi hardware the capabilities name, its service not running: a clear hint.
        let radio = Presence {
            wifi: Some(true),
            ..p
        };
        let all = tiles(&radio, &v, &none);
        let wifi = all.iter().find(|t| t.id == TileId::Wifi).unwrap();
        assert_eq!(wifi.avail, Avail::Disabled("desk.reason.service_down"));
        assert_eq!(
            short_reason("desk.reason.service_down"),
            "desk.reason.short.service_down"
        );
        let no_wifi = Presence {
            wifi: Some(false),
            ..p
        };
        assert!(!tiles(&no_wifi, &v, &none)
            .iter()
            .any(|t| t.id == TileId::Wifi));
        let offline = tiles(&Presence::default(), &v, &none);
        assert!(offline
            .iter()
            .filter(|t| t.id.setting().is_some())
            .all(|t| !matches!(t.avail, Avail::Ready)));
        assert_eq!(PowerMode::Saver.next(), PowerMode::Performance);
        assert_eq!(PowerMode::parse("saver"), Some(PowerMode::Saver));
        assert_eq!(PowerMode::parse("x"), None);
        assert!(TileId::ALL.iter().all(|t| !t.name_key().is_empty()));
    }

    #[test]
    fn the_radio_tiles_follow_the_network_service() {
        let p = Presence {
            settings: true,
            ..Presence::default()
        };
        let mut svc = Services {
            net: Some(NetState {
                wifi_present: true,
                wifi_on: true,
                wifi_switch_off: false,
                ssid: None,
                signal_percent: None,
                wired: None,
                airplane: true,
                airplane_possible: true,
                metered: false,
                networks_supported: false,
                ..NetState::default()
            }),
            ..Services::default()
        };
        let wifi = service_tile(TileId::Wifi, &p, &svc).unwrap();
        assert_eq!(wifi.avail, Avail::Disabled("desk.reason.airplane"));
        let plane = service_tile(TileId::Airplane, &p, &svc).unwrap();
        assert!(plane.on && plane.avail == Avail::Ready);
        assert_eq!(
            list_reason(TileId::Wifi, &svc),
            Some("desk.reason.no_wifi_device")
        );
        svc.net.as_mut().unwrap().wifi_present = false;
        assert!(
            service_tile(TileId::Wifi, &p, &svc).is_none(),
            "no radio: no tile"
        );
    }
}
