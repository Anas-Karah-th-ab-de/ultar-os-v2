//! The one-line state of Wi-Fi, Bluetooth, energy and the mobile network in the compact list
//! of areas (plan UI-UMBAU B2), from what the services report: the network name or "off",
//! Bluetooth on or off with the number of connected devices, the battery or mains power,
//! mobile data on or off (settingsd). "Not available" only when the service is missing.

use super::k;
use crate::state::State;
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
    let Some(p) = state.status.power else {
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

/// Mobile data on or off (`mobile.data` of settingsd; the SIM and the network are only
/// known to the call service, whose state the app may not read).
fn cellular(state: &State) -> Option<Label> {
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
