//! The compact list of areas says the real state of Wi-Fi, Bluetooth, energy and the mobile
//! network (plan UI-UMBAU B2, scenario S06) - "not available" only where the service is
//! missing.

mod common;

use common::*;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::net::{LinkState, NetLink, NetState};
use ultar_bus::messages::power::{PowerProfile, PowerSource, PowerState, ThermalLevel};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn list(world: &Shared) -> (App, Vec<String>) {
    let mut app = app(
        world,
        Lang::En,
        ThemeKind::Dark,
        Size::new(360.0, 712.0),
        "displays",
    );
    let back = app.view.node(Act::Back).expect("back");
    click(&mut app, back);
    assert!(app.state.compact_list);
    let texts = app
        .ui
        .a11y_tree()
        .iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect();
    (app, texts)
}

fn power(source: PowerSource, battery: Option<u8>) -> PowerState {
    PowerState {
        source,
        battery_percent: battery,
        charging: false,
        profile: PowerProfile::Balanced,
        thermal: ThermalLevel::Normal,
    }
}

#[test]
fn s06_the_compact_list_says_the_real_state() {
    let tr = translator(Lang::En);
    let missing = tr.t("app.settings.summary.no_service").into_owned();
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            wifi_present: true,
            wifi_on: true,
            ssid: Some("KM-Office".into()),
            wifi_link: Some(NetLink {
                state: LinkState::Connected,
                ..NetLink::default()
            }),
            ..NetState::default()
        });
        w.bluetooth = Some(BluetoothState {
            present: true,
            on: true,
            connected: 2,
            ..BluetoothState::default()
        });
        w.system.power = Some(power(PowerSource::Battery, Some(76)));
    }
    let (_, texts) = list(&world);
    let has = |part: &str| texts.iter().any(|t| t.contains(part));
    assert!(has("KM-Office"), "{texts:?}");
    assert!(has("76"), "battery: {texts:?}");
    assert!(has("2"), "connected Bluetooth devices: {texts:?}");
    let data_off = tr.t("app.settings.summary.cellular.data_off").into_owned();
    assert!(has(&data_off), "mobile data (settingsd): {texts:?}");
    assert!(!has(&missing), "nothing missing: {texts:?}");

    // Wi-Fi off, Bluetooth off, on mains
    {
        let mut w = world.borrow_mut();
        w.net.as_mut().unwrap().wifi_on = false;
        w.bluetooth.as_mut().unwrap().on = false;
        w.system.power = Some(power(PowerSource::External, None));
    }
    let (_, texts) = list(&world);
    for key in [
        "app.settings.summary.wifi.off",
        "app.settings.summary.bluetooth.off",
        "app.settings.summary.power.mains",
    ] {
        let text = tr.t(key).into_owned();
        assert!(texts.contains(&text), "{key}: {texts:?}");
    }

    // only a missing service says so
    let world = board_world(1, true);
    let (_, texts) = list(&world);
    let n = texts.iter().filter(|t| **t == missing).count();
    assert_eq!(
        n, 3,
        "Wi-Fi, Bluetooth, energy without their services: {texts:?}"
    );
}

/// S06: the mobile line from `modem.summary` (SIM, network, signal, data), which Settings
/// may read - not from the call state, which it may not.
#[test]
fn s06_the_mobile_line_says_sim_network_signal_and_data() {
    use ultar_bus::messages::call::Cellular;
    use ultar_bus::messages::modem::ModemSummary;
    let tr = translator(Lang::En);
    let world = board_world(1, true);
    world.borrow_mut().system.connect.modem = Some(ModemSummary {
        cellular: Cellular::Ready,
        sim: true,
        network: Some("41701".into()),
        signal_bars: Some(3),
        data_on: true,
    });
    let (_, texts) = list(&world);
    let line = texts
        .iter()
        .any(|t| t.contains("41701") && t.contains("3\u{2069}/4"));
    assert!(line, "network and signal: {texts:?}");
    let without_sim = ModemSummary {
        cellular: Cellular::NoSim,
        ..ModemSummary::default()
    };
    world.borrow_mut().system.connect.modem = Some(without_sim);
    let (_, texts) = list(&world);
    let no_sim = tr.t("app.settings.summary.cellular.no_sim").into_owned();
    assert!(texts.contains(&no_sim), "{texts:?}");
}
