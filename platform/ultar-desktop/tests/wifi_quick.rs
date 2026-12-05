//! S03 from the quick settings: disconnect, "connect automatically" and a hidden network –
//! the same contract calls as Settings › Wi-Fi (`net.disconnect`, `net.set_auto_connect`,
//! `net.join_hidden`), the typed name kept while the security is chosen, a missing name or
//! password said at its field, the answer shown in the same step.

mod common;

use common::*;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    JoinOutcome, NetState, NetworkInfo, SavedNetwork, WifiLink, WifiPhase, WifiSecurity,
};
use ultar_desktop::model::quick::TileId;
use ultar_desktop::model::services::Call;
use ultar_desktop::model::{Open, QuickPage};
use ultar_desktop::shell::{Effect, Outcome};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use ultar_ui::tokens::ThemeKind;

fn harness() -> Harness {
    let mut d = board_desktop(Lang::En, ThemeKind::Dark);
    d.svc.net = Some(NetState {
        wifi_present: true,
        wifi_on: true,
        ssid: Some("KM-Office".into()),
        signal_percent: Some(80),
        networks_supported: true,
        ..NetState::default()
    });
    d.svc.wifi.link = Some(WifiLink {
        phase: WifiPhase::Connected,
        ssid: Some("KM-Office".into()),
        signal_percent: Some(80),
        address: Some("192.168.1.20/24".into()),
        router: None,
        dns: Vec::new(),
    });
    d.presence.net_service = true;
    d.presence.bus = true;
    let mut h = Harness::with(d, Lang::En, ThemeKind::Dark);
    h.shell.d.open = Open::Quick(QuickPage::Tiles);
    h.apply(Outcome::surfaces());
    h.click_popup(Target::TileMore(TileId::Wifi));
    h.take();
    h.shell.d.svc.wifi.set_networks(vec![NetworkInfo {
        ssid: "KM-Office".into(),
        bssid: "aa:bb:cc:dd:ee:ff".into(),
        signal_percent: 80,
        frequency_mhz: 5180,
        security: WifiSecurity::Wpa2Personal,
        known: true,
        joinable: true,
        connected: true,
    }]);
    h.shell.d.svc.wifi.set_saved(vec![SavedNetwork {
        ssid: "KM-Office".into(),
        auto_connect: true,
        hidden: false,
    }]);
    h.apply(Outcome::surfaces());
    h
}

#[test]
fn the_connected_network_can_be_left_and_set_to_connect_automatically() {
    let mut h = harness();
    h.click_popup(Target::WifiDisconnect);
    assert_eq!(h.take(), vec![Effect::Service(Call::Disconnect)]);
    let auto = Target::WifiAuto("KM-Office".into());
    assert!(
        h.popup_target(&auto),
        "only for the saved, connected network"
    );
    h.click_popup(auto);
    assert_eq!(
        h.take(),
        vec![
            Effect::Service(Call::SetAutoConnect("KM-Office".into(), false)),
            Effect::Service(Call::Saved)
        ]
    );
}

#[test]
fn a_hidden_network_is_joined_by_name_security_and_password() {
    let mut h = harness();
    h.click_popup(Target::WifiHidden);
    assert_eq!(h.shell.d.open, Open::Quick(QuickPage::WifiJoin));
    assert!(h.popup_target(&Target::HiddenName));
    // Empty name: said at the field, nothing sent.
    let out = h.shell.join_with(Secret::new("x".into()));
    h.apply(out);
    assert!(h.take().is_empty());
    let p = h.popup.as_ref().unwrap();
    let name = p.view.node(&Target::HiddenName).unwrap();
    assert!(p.view.ui.error(name).is_some());
    // The typed name stays while the security is chosen.
    h.type_popup("Hidden-Lab");
    let out = h
        .shell
        .on_popup(&Target::HiddenSecurity, &ActionKind::Selected(1));
    h.apply(out);
    assert_eq!(h.popup_text(&Target::HiddenName), "Hidden-Lab");
    // A secured network needs a password: said at the password field.
    let out = h.shell.join_with(Secret::default());
    h.apply(out);
    assert!(h.take().is_empty());
    let p = h.popup.as_ref().unwrap();
    let field = p.view.node(&Target::JoinPassword).unwrap();
    assert!(p.view.ui.error(field).is_some());
    // With it: one `net.join_hidden`.
    let out = h.shell.join_with(Secret::new("geheim123".into()));
    h.apply(out);
    assert_eq!(
        h.take(),
        vec![Effect::Service(Call::JoinHidden(
            "Hidden-Lab".into(),
            WifiSecurity::Wpa3Personal,
            Some(Secret::new("geheim123".into())),
            true
        ))]
    );
    // A wrong password: the step stays, says why; connected: back to the networks.
    let (out, say) = h
        .shell
        .joined("Hidden-Lab", Some(JoinOutcome::WrongPassword));
    h.apply(out);
    assert!(!say && h.shell.d.open == Open::Quick(QuickPage::WifiJoin));
    let out = h.shell.join_with(Secret::new("richtig123".into()));
    h.apply(out);
    h.take();
    let (out, _) = h.shell.joined("Hidden-Lab", Some(JoinOutcome::Connected));
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Quick(QuickPage::Wifi));
}

#[test]
fn an_open_hidden_network_is_joined_without_password() {
    let mut h = harness();
    h.click_popup(Target::WifiHidden);
    h.type_popup("Gast");
    let out = h
        .shell
        .on_popup(&Target::HiddenSecurity, &ActionKind::Selected(2));
    h.apply(out);
    assert!(!h.popup_target(&Target::JoinPassword), "no password field");
    let out = h.shell.join_with(Secret::default());
    h.apply(out);
    assert_eq!(
        h.take(),
        vec![Effect::Service(Call::JoinHidden(
            "Gast".into(),
            WifiSecurity::Open,
            None,
            true
        ))]
    );
}
