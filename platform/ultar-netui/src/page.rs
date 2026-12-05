//! What a Wi-Fi page and a one-line summary show, from the network service's state
//! (`net.state`) and the last list: every state has its own words and way out on the
//! surface (plan UI-UMBAU R3: loading, empty, ready, error).

use crate::wifi::{shown_name, Wifi};
use ultar_bus::messages::net::{LinkState, NetState};

/// The state of a Wi-Fi page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiPage {
    /// The network service cannot be read.
    NoService,
    /// No Wi-Fi adapter (the way out: the cable).
    NoAdapter,
    /// A hardware switch blocks the radio (only the switch can change it).
    Blocked,
    /// The radio is off (the way out: switch it on).
    Off,
    /// The service cannot list networks in this release.
    NoList,
    /// The list is asked for.
    Loading,
    /// No network is in range (the way out: search again).
    Empty,
    /// Networks are listed.
    Ready,
}

/// The state of a Wi-Fi page (`net`: `None` when the service cannot be read).
pub fn wifi_page(net: Option<&NetState>, wifi: &Wifi) -> WifiPage {
    let Some(net) = net else {
        return WifiPage::NoService;
    };
    if !net.wifi_present || net.wifi_link.is_none() {
        WifiPage::NoAdapter
    } else if net.wifi_switch_off {
        WifiPage::Blocked
    } else if !net.wifi_on {
        WifiPage::Off
    } else if !net.networks_supported {
        WifiPage::NoList
    } else if wifi.networks.is_none() {
        WifiPage::Loading
    } else if wifi.listed().is_empty() {
        WifiPage::Empty
    } else {
        WifiPage::Ready
    }
}

/// The one-line state of Wi-Fi (a list of areas, a status card).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WifiSummary {
    /// The network service cannot be read.
    NoService,
    /// No Wi-Fi adapter.
    NoAdapter,
    /// The radio is off (or blocked).
    Off,
    /// Connected to this network (name as shown).
    Connected(String),
    /// On, not connected.
    NotConnected,
}

/// The network Wi-Fi is connected to. A name left from an earlier connection next to a link
/// that is down is not a connection.
pub fn connected_name(net: &NetState) -> Option<&str> {
    let down = net
        .wifi_link
        .as_ref()
        .is_some_and(|l| !matches!(l.state, LinkState::Connected | LinkState::Connecting));
    net.ssid.as_deref().filter(|s| !down && !s.is_empty())
}

/// The one-line state of Wi-Fi.
pub fn wifi_summary(net: Option<&NetState>) -> WifiSummary {
    let Some(net) = net else {
        return WifiSummary::NoService;
    };
    if !net.wifi_present {
        return WifiSummary::NoAdapter;
    }
    if !net.wifi_on || net.wifi_switch_off {
        return WifiSummary::Off;
    }
    match connected_name(net) {
        Some(ssid) => WifiSummary::Connected(shown_name(ssid)),
        None => WifiSummary::NotConnected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::net::{NetLink, WifiSecurity};

    fn on() -> NetState {
        NetState {
            wifi_present: true,
            wifi_on: true,
            networks_supported: true,
            wifi_link: Some(NetLink::default()),
            ..NetState::default()
        }
    }

    #[test]
    fn every_state_of_the_page() {
        let mut wifi = Wifi::default();
        assert_eq!(wifi_page(None, &wifi), WifiPage::NoService);
        assert_eq!(
            wifi_page(Some(&NetState::default()), &wifi),
            WifiPage::NoAdapter
        );
        let mut net = on();
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::Loading);
        wifi.set_networks(Vec::new());
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::Empty);
        let n = crate::wifi::tests::net("home", 50, WifiSecurity::Wpa2Personal);
        wifi.set_networks(vec![n]);
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::Ready);
        net.networks_supported = false;
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::NoList);
        net.wifi_on = false;
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::Off);
        net.wifi_switch_off = true;
        assert_eq!(wifi_page(Some(&net), &wifi), WifiPage::Blocked);
    }

    #[test]
    fn the_summary_says_name_off_or_why_not() {
        assert_eq!(wifi_summary(None), WifiSummary::NoService);
        assert_eq!(
            wifi_summary(Some(&NetState::default())),
            WifiSummary::NoAdapter
        );
        let mut net = on();
        assert_eq!(wifi_summary(Some(&net)), WifiSummary::NotConnected);
        net.ssid = Some("KM-Office".into());
        assert_eq!(
            wifi_summary(Some(&net)),
            WifiSummary::NotConnected,
            "a name next to a link that is down"
        );
        net.wifi_link.as_mut().unwrap().state = LinkState::Connected;
        assert_eq!(
            wifi_summary(Some(&net)),
            WifiSummary::Connected("KM-Office".into())
        );
        net.wifi_on = false;
        assert_eq!(wifi_summary(Some(&net)), WifiSummary::Off);
    }
}
