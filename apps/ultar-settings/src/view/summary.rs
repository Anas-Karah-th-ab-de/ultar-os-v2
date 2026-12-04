//! The one-line state of Wi-Fi, Bluetooth, energy and the mobile network in the compact list
//! of areas (plan UI-UMBAU B2), from what the services report: the network name or "off",
//! Bluetooth on or off with the number of connected devices, the battery or mains power,
//! the mobile line (`modem.summary`: no SIM, airplane, no network, or the network with its
//! signal and data; without the topic, mobile data on or off from settingsd). "Not
//! available" only when the service is missing.

use super::k;
use crate::state::State;
use ultar_bus::messages::call::Cellular;
use ultar_bus::messages::modem::ModemSummary;
use ultar_bus::messages::settings::SettingValue;
use ultar_netui::WifiSummary;
use ultar_ui::widgets::Label;

const MISSING: &str = "app.settings.summary.no_service";

/// The line of area `id`; `None` for areas this module does not speak for.
pub(super) fn of(state: &State, id: &str) -> Option<Label> {
    Some(match id {
        "wifi" => wifi(state),
        "bluetooth" => bluetooth(state),
        "power" => power(state),
        "cellular" => cellular(state)?,
        _ => return None,
    })
}

fn wifi(state: &State) -> Label {
    match ultar_netui::wifi_summary(state.status.net.as_ref()) {
        WifiSummary::NoService => k(MISSING),
        WifiSummary::NoAdapter => k("app.settings.summary.wifi.none"),
        WifiSummary::Off => k("app.settings.summary.wifi.off"),
        WifiSummary::NotConnected => k("app.settings.summary.wifi.not_connected"),
        WifiSummary::Connected(name) => Label::data(&name),
    }
}

fn bluetooth(state: &State) -> Label {
    match &state.status.bluetooth {
        None => k(MISSING),
        Some(b) if !b.present => k("app.settings.summary.bluetooth.none"),
        Some(b) if !b.on => k("app.settings.summary.bluetooth.off"),
        Some(b) if b.connected == 0 => k("app.settings.summary.bluetooth.on"),
        Some(b) => Label::key_count(
            "app.settings.summary.bluetooth.connected",
            "count",
            i64::from(b.connected),
        ),
    }
}

fn power(state: &State) -> Label {
    let Some(p) = state.status.lines.power else {
        return k(MISSING);
    };
    match p.battery_percent {
        Some(percent) => {
            let key = if p.charging {
                "app.settings.summary.power.charging"
            } else {
                "app.settings.summary.power.battery"
            };
            Label::key_with(key, &[("percent", &percent.min(100).to_string())])
        }
        None => k("app.settings.summary.power.mains"),
    }
}

/// The mobile line from `modem.summary` (never call data); without it, mobile data on or
/// off (`mobile.data` of settingsd).
fn cellular(state: &State) -> Option<Label> {
    if let Some(m) = &state.status.lines.modem {
        return Some(line(m));
    }
    if state.panels_error.is_some() {
        return Some(k(MISSING));
    }
    let item = state
        .panel("mobile")?
        .items
        .iter()
        .find(|i| i.key == "mobile.data")?;
    Some(match item.value {
        SettingValue::Flag(true) => k("app.settings.summary.cellular.data_on"),
        SettingValue::Flag(false) => k("app.settings.summary.cellular.data_off"),
        _ => return None,
    })
}

/// The line of `modem.summary`.
fn line(m: &ModemSummary) -> Label {
    let key = match m.cellular {
        Cellular::NoModem => "app.settings.summary.cellular.no_modem",
        Cellular::NoSim => "app.settings.summary.cellular.no_sim",
        Cellular::Airplane => "app.settings.summary.cellular.airplane",
        Cellular::NoNetwork => "app.settings.summary.cellular.no_network",
        Cellular::EmergencyOnly => "app.settings.summary.cellular.emergency",
        Cellular::Ready => {
            let network = m.network.clone().unwrap_or_default();
            let bars = m
                .signal_bars
                .map_or_else(|| "–".to_owned(), |b| b.min(4).to_string());
            let key = if m.data_on {
                "app.settings.summary.cellular.ready_data"
            } else {
                "app.settings.summary.cellular.ready"
            };
            return Label::key_with(key, &[("network", &network), ("bars", &bars)]);
        }
    };
    k(key)
}
