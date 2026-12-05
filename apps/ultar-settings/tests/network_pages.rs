//! Settings › Network and Settings › Wi-Fi each show their own interface from `net.state`
//! (before, both pages showed the same rows): Network the wired interfaces with MAC, address,
//! router, DNS and speed, Wi-Fi the Wi-Fi interface – or "No Wi-Fi adapter" on a machine
//! without one (a VMware guest with only a wired card). At 1024x768, in ar/en/de.

mod common;

use common::*;
use ultar_bus::messages::net::{
    AddressMethod, Internet, LinkKind, LinkState, NetLink, NetState, WifiRadio, WifiSecurity,
    WifiStandard, Wired,
};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn texts(app: &mut ultar_settings::App) -> Vec<String> {
    app.ui
        .a11y_tree()
        .iter()
        .filter_map(|n| n.name.as_ref())
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect()
}

fn page(net: &NetState, lang: Lang, area: &str) -> Vec<String> {
    let world = board_world(1, false);
    world.borrow_mut().net = Some(net.clone());
    let mut app = app(
        &world,
        lang,
        ThemeKind::Dark,
        content_size(1024.0, 768.0),
        area,
    );
    assert_eq!(app.state.status.error, None, "{area}");
    texts(&mut app)
}

fn has(texts: &[String], part: &str) -> bool {
    texts.iter().any(|t| t.contains(part))
}

fn eth() -> NetLink {
    NetLink {
        name: "eth0".into(),
        kind: LinkKind::Ethernet,
        mac: "00:0c:29:aa:bb:cc".into(),
        driver: Some("vmxnet3".into()),
        state: LinkState::Connected,
        speed_mbit: Some(10_000),
        method: AddressMethod::Dhcp,
        address: Some("192.168.100.50/24".into()),
        gateway: Some("192.168.100.1".into()),
        dns: vec!["192.168.100.1".into(), "1.1.1.1".into()],
        lease_secs: Some(3600),
        ipv6: Vec::new(),
    }
}

fn wlan() -> NetLink {
    NetLink {
        name: "wlan0".into(),
        kind: LinkKind::Wifi,
        mac: "a4:b1:c1:00:11:22".into(),
        driver: None,
        state: LinkState::Connected,
        speed_mbit: Some(866),
        method: AddressMethod::Dhcp,
        address: Some("10.20.30.40/24".into()),
        gateway: Some("10.20.30.1".into()),
        dns: vec!["10.20.30.1".into()],
        lease_secs: None,
        ipv6: Vec::new(),
    }
}

fn both() -> NetState {
    NetState {
        wifi_present: true,
        wifi_on: true,
        ssid: Some("Werkstatt".into()),
        signal_percent: Some(71),
        wired: Some(Wired {
            speed_mbit: Some(10_000),
        }),
        ethernet: vec![eth()],
        wifi_link: Some(wlan()),
        internet: Internet::Connected,
        ..NetState::default()
    }
}

#[test]
fn network_and_wifi_pages_show_their_own_interface() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let net = page(&both(), lang, "network");
        for own in [
            "eth0 (vmxnet3)",
            "00:0c:29:aa:bb:cc",
            "192.168.100.50/24",
            "192.168.100.1, 1.1.1.1",
            "10000 Mbit/s",
        ] {
            assert!(has(&net, own), "{lang:?} network: {own} in {net:?}");
        }
        for other in ["wlan0", "a4:b1:c1:00:11:22", "10.20.30.40", "Werkstatt"] {
            assert!(!has(&net, other), "{lang:?} network shows Wi-Fi: {other}");
        }
        let wifi = page(&both(), lang, "wifi");
        for own in [
            "wlan0",
            "a4:b1:c1:00:11:22",
            "10.20.30.40/24",
            "10.20.30.1",
            "Werkstatt",
            "71 %",
        ] {
            assert!(has(&wifi, own), "{lang:?} wifi: {own} in {wifi:?}");
        }
        for other in ["eth0", "00:0c:29:aa:bb:cc", "192.168.100.50", "vmxnet3"] {
            assert!(!has(&wifi, other), "{lang:?} wifi shows the cable: {other}");
        }
    }
}

#[test]
fn wifi_page_says_no_adapter_and_network_page_says_no_cable() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        // a VMware guest: one wired card, no Wi-Fi
        let wired_only = NetState {
            wifi_link: None,
            wifi_present: false,
            wifi_on: false,
            ssid: None,
            signal_percent: None,
            ..both()
        };
        let wifi = page(&wired_only, lang, "wifi");
        let none = tr(lang, "app.settings.status.net.no_wifi_adapter");
        assert!(has(&wifi, &none), "{lang:?}: {none} in {wifi:?}");
        for other in ["eth0", "192.168.100.50", "00:0c:29:aa:bb:cc"] {
            assert!(!has(&wifi, other), "{lang:?} wifi shows the cable: {other}");
        }
        let net = page(&wired_only, lang, "network");
        assert!(has(&net, "192.168.100.50/24"), "{lang:?}");
        assert!(!has(&net, &none), "{lang:?}");

        // cable pulled: the interface stays, with its state and without an address
        let mut pulled = wired_only.clone();
        pulled.wired = None;
        pulled.internet = Internet::Offline;
        pulled.ethernet[0] = NetLink {
            state: LinkState::NoCarrier,
            speed_mbit: None,
            address: None,
            gateway: None,
            dns: Vec::new(),
            lease_secs: None,
            ..eth()
        };
        let net = page(&pulled, lang, "network");
        assert!(has(&net, "eth0 (vmxnet3)"), "{lang:?}");
        assert!(has(&net, &tr(lang, "app.settings.status.net.no_cable")));
        assert!(has(
            &net,
            &tr(lang, "app.settings.status.net.internet.offline")
        ));
        assert!(!has(&net, "192.168.100.50"), "{lang:?}");

        // no wired card: the Network page says so
        let wifi_only = NetState {
            ethernet: Vec::new(),
            wired: None,
            ..both()
        };
        let net = page(&wifi_only, lang, "network");
        assert!(has(
            &net,
            &tr(lang, "app.settings.status.net.no_wired_adapter")
        ));
        assert!(!has(&net, "wlan0"), "{lang:?}");
    }
}

/// The owner's machine (4.12.2026): two wired ports, the second with a cable at 100 Mbit/s,
/// and a Wi-Fi adapter that is on but not connected.
fn cable_up_wifi_idle() -> NetState {
    let port = |name: &str, mac: &str| NetLink {
        name: name.into(),
        mac: mac.into(),
        driver: Some("gen-ixgbe".into()),
        ..eth()
    };
    NetState {
        wifi_present: true,
        wifi_on: true,
        networks_supported: true,
        wired: Some(Wired {
            speed_mbit: Some(100),
        }),
        ethernet: vec![
            NetLink {
                state: LinkState::NoCarrier,
                speed_mbit: None,
                address: None,
                gateway: None,
                dns: Vec::new(),
                lease_secs: None,
                ..port("eth0", "78:55:36:04:b2:94")
            },
            NetLink {
                speed_mbit: Some(100),
                address: Some("192.168.100.70/24".into()),
                gateway: Some("192.168.100.1".into()),
                dns: vec!["192.168.88.11".into(), "8.8.8.8".into()],
                ..port("eth1", "78:55:36:04:b2:95")
            },
        ],
        wifi_link: Some(NetLink {
            driver: Some("gen-iwl".into()),
            mac: "20:bd:1d:c7:f4:4d".into(),
            state: LinkState::NoCarrier,
            speed_mbit: None,
            address: None,
            gateway: None,
            dns: Vec::new(),
            ..wlan()
        }),
        internet: Internet::Connected,
        ..NetState::default()
    }
}

fn count(texts: &[String], whole: &str) -> usize {
    texts.iter().filter(|t| t.as_str() == whole).count()
}

/// The texts of `key` in `lang`.
fn tr(lang: Lang, key: &str) -> String {
    translator(lang).t(key).into_owned()
}

/// The Wi-Fi page of [`cable_up_wifi_idle`]: on, not connected, the adapter - and no network,
/// speed, address, router or DNS row at all (before: those rows stood there with "None", like
/// the rows of the cable).
fn idle_wifi_page_keeps_to_itself(state: &NetState, lang: Lang) {
    let wifi = page(state, lang, "wifi");
    for own in ["wlan0 (gen-iwl)", "20:bd:1d:c7:f4:4d"] {
        assert!(has(&wifi, own), "{lang:?} wifi: {own} in {wifi:?}");
    }
    assert!(has(&wifi, &tr(lang, "app.settings.status.not_connected")));
    for key in [
        "app.settings.status.net.ssid",
        "app.settings.status.net.signal",
        "app.settings.status.net.address",
        "app.settings.status.net.gateway",
        "app.settings.status.net.dns",
        "app.settings.status.net.speed",
        "app.settings.status.net.link_speed",
        "app.settings.status.net.ip_card",
        "app.settings.status.connected",
    ] {
        let label = tr(lang, key);
        assert_eq!(count(&wifi, &label), 0, "{lang:?} wifi shows {key}");
    }
    for other in [
        "eth0",
        "eth1",
        "192.168.100.70",
        "192.168.100.1",
        "8.8.8.8",
        "100 Mbit/s",
        "78:55:36",
        "gen-ixgbe",
    ] {
        assert!(!has(&wifi, other), "{lang:?} wifi shows the cable: {other}");
    }
}

/// The network page of [`cable_up_wifi_idle`]: one card per port, each with its name; only
/// the port with the cable has speed, address, router and DNS.
fn network_page_shows_the_ports_alone(state: &NetState, lang: Lang) {
    let net = page(state, lang, "network");
    for own in [
        "eth0 (gen-ixgbe)",
        "eth1 (gen-ixgbe)",
        "78:55:36:04:b2:94",
        "78:55:36:04:b2:95",
        "192.168.100.70/24",
        "192.168.88.11, 8.8.8.8",
        "100 Mbit/s",
    ] {
        assert!(has(&net, own), "{lang:?} network: {own} in {net:?}");
    }
    let heads = net
        .iter()
        .filter(|t| !t.contains('(') && (t.contains("eth0") || t.contains("eth1")))
        .count();
    assert_eq!(heads, 2, "{lang:?}: a heading per port in {net:?}");
    assert!(has(&net, &tr(lang, "app.settings.status.net.no_cable")));
    for key in [
        "app.settings.status.net.address",
        "app.settings.status.net.gateway",
        "app.settings.status.net.dns",
        "app.settings.status.net.speed",
    ] {
        let label = tr(lang, key);
        assert_eq!(count(&net, &label), 1, "{lang:?}: {key} only for eth1");
    }
    for other in ["wlan0", "20:bd:1d", "gen-iwl"] {
        assert!(!has(&net, other), "{lang:?} network shows Wi-Fi: {other}");
    }
}

#[test]
fn with_the_cable_up_and_wifi_idle_no_page_borrows_from_the_other_interface() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let state = cable_up_wifi_idle();
        idle_wifi_page_keeps_to_itself(&state, lang);
        network_page_shows_the_ports_alone(&state, lang);
    }
}

/// [`cable_up_wifi_idle`] with Wi-Fi connected: Wi-Fi 5 at 80 MHz on channel 36, WPA2.
fn wifi_connected() -> NetState {
    NetState {
        ssid: Some("Code-Craft-tech".into()),
        signal_percent: Some(78),
        wifi_link: Some(wlan()),
        wifi_radio: Some(WifiRadio {
            bssid: "34:0a:33:f5:3a:d8".into(),
            frequency_mhz: 5180,
            security: WifiSecurity::Wpa2Personal,
            standard: Some(WifiStandard::Ac),
            width_mhz: Some(80),
        }),
        ..cable_up_wifi_idle()
    }
}

#[test]
fn a_wifi_connection_shows_protocol_security_band_and_speed_on_its_page_only() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let state = wifi_connected();
        let wifi = page(&state, lang, "wifi");
        // the security type in the page's language (Arabic: "WPA2 الشخصي")
        let wpa2 = tr(lang, "app.settings.status.net.security.wpa2");
        for own in [
            "Code-Craft-tech",
            "Wi-Fi 5 (802.11ac)",
            wpa2.as_str(),
            "80 MHz",
            "866 Mbit/s",
            "78 %",
            "34:0a:33:f5:3a:d8",
            "10.20.30.40/24",
            "10.20.30.1",
        ] {
            assert!(has(&wifi, own), "{lang:?} wifi: {own} in {wifi:?}");
        }
        // band and channel in one value: "5 GHz, channel 36"
        let band = wifi
            .iter()
            .find(|t| t.contains("36") && t.contains('5') && !t.contains(':'))
            .unwrap_or_else(|| panic!("{lang:?}: band and channel in {wifi:?}"));
        assert!(!band.contains("2.4") && !band.contains("2,4"), "{band}");
        for key in [
            "app.settings.status.net.protocol",
            "app.settings.status.net.security",
            "app.settings.status.net.band",
            "app.settings.status.net.width",
            "app.settings.status.net.link_speed",
            "app.settings.status.net.ip_card",
            "app.settings.status.net.adapter_card",
        ] {
            assert_eq!(count(&wifi, &tr(lang, key)), 1, "{lang:?} wifi: {key}");
        }
        for other in ["eth1", "192.168.100.70", "100 Mbit/s", "8.8.8.8"] {
            assert!(!has(&wifi, other), "{lang:?} wifi shows the cable: {other}");
        }
        let net = page(&state, lang, "network");
        for other in [
            "Code-Craft-tech",
            "802.11ac",
            "866 Mbit/s",
            "34:0a:33",
            "10.20.30.40",
            "WPA2",
        ] {
            assert!(!has(&net, other), "{lang:?} network shows Wi-Fi: {other}");
        }
        assert!(has(&net, "192.168.100.70/24") && has(&net, "100 Mbit/s"));
    }
}

#[test]
fn the_radio_details_stay_away_while_wifi_is_not_connected() {
    // a stale radio record next to an idle link (the service clears it; the page must not rely on that)
    let state = NetState {
        wifi_radio: Some(WifiRadio {
            bssid: "34:0a:33:f5:3a:d7".into(),
            frequency_mhz: 2412,
            security: WifiSecurity::Wpa2Personal,
            standard: Some(WifiStandard::N),
            width_mhz: Some(20),
        }),
        ssid: Some("Code-Craft-tech".into()),
        signal_percent: Some(90),
        ..cable_up_wifi_idle()
    };
    let wifi = page(&state, Lang::En, "wifi");
    for stale in [
        "802.11n",
        "34:0a:33",
        "Code-Craft-tech",
        "90 %",
        "20 MHz",
        "WPA2",
    ] {
        assert!(!has(&wifi, stale), "{stale} in {wifi:?}");
    }
}
