//! Scenarios of the phone shell (UI plan §6 stage 3, P5): a tap sequence and what it does –
//! the effect for the services (the bus call that follows) and the state the person sees.
//! Wi-Fi from the quick settings with the shared model (S01–S03 on the phone), the theme
//! tile through `ultar-look` (S07), the recording marks and the shield from the system's
//! reports (S23, S24), the lock screen's names and its security line (S14, S25), only tiles
//! with their ability (B10), recent apps from the bottom edge.

mod common;

use common::*;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::net::{JoinOutcome, NetLink, NetState, NetworkInfo, WifiSecurity};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_mobile::click::Click;
use ultar_mobile::model::quick::Toggle;
use ultar_mobile::model::{Mobile, Panel, Screen, WinAction, Window};
use ultar_mobile::{Effect, MobileApp};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// Every text the screen reader would say now (without the marks that isolate arguments).
fn said(a: &mut MobileApp) -> String {
    a.ui().layout();
    let tree = a.ui().a11y_tree();
    let tr = a.ui().translator().clone();
    tree.iter()
        .map(|n| n.describe(&tr))
        .collect::<Vec<_>>()
        .join("\n")
        .replace(['\u{2068}', '\u{2069}'], "")
}

fn net_on() -> NetState {
    NetState {
        wifi_present: true,
        wifi_on: true,
        airplane_possible: true,
        networks_supported: true,
        wifi_link: Some(NetLink::default()),
        ..NetState::default()
    }
}

fn network(ssid: &str, security: WifiSecurity, known: bool) -> NetworkInfo {
    NetworkInfo {
        ssid: ssid.into(),
        bssid: String::new(),
        signal_percent: 70,
        frequency_mhz: 2412,
        security,
        known,
        joinable: true,
        connected: false,
    }
}

fn quick(lang: Lang, m: Mobile) -> MobileApp {
    let mut a = app(lang, ThemeKind::Dark, m);
    tap(&mut a, &Click::Status);
    assert_eq!(a.model.screen, Screen::Quick);
    a
}

fn rebuilt(a: &mut MobileApp) {
    a.rebuild().unwrap();
}

#[test]
fn s01_wifi_from_the_quick_settings_joins_with_the_typed_password() {
    let mut m = sample(false);
    m.status.net = Some(net_on());
    let mut a = quick(Lang::En, m);
    assert_eq!(
        tap(&mut a, &Click::ToggleMore(Toggle::Wifi)),
        vec![Effect::WifiScan]
    );
    // R3 loading: the list is asked for
    assert!(said(&mut a).contains("Looking for networks"));
    a.model.wifi.set_networks(vec![
        network("Cafe", WifiSecurity::Open, false),
        network("KM-Office", WifiSecurity::Wpa2Personal, false),
    ]);
    rebuilt(&mut a);
    // an open network joins without asking
    let open = tap(&mut a, &Click::Network("Cafe".into()));
    assert_eq!(
        open,
        vec![Effect::WifiJoin {
            ssid: "Cafe".into(),
            secret: None,
            remember: true
        }]
    );
    a.model.wifi.joined("Cafe", Some(JoinOutcome::Connected));
    rebuilt(&mut a);
    // a secured one asks for the password in the same sheet
    assert!(tap(&mut a, &Click::Network("KM-Office".into())).is_empty());
    assert!(a.model.wifi.joining.is_some());
    let field = a.built().wifi_password.expect("the password field");
    a.ui().set_text(field, "secret-pass").unwrap();
    let join = tap(&mut a, &Click::WifiJoin);
    match join.as_slice() {
        [Effect::WifiJoin {
            ssid,
            secret: Some(secret),
            remember: true,
        }] => {
            assert_eq!(ssid, "KM-Office");
            assert_eq!(secret.expose(), "secret-pass");
        }
        other => panic!("{other:?}"),
    }
    let field = a.built().wifi_password.unwrap();
    assert_eq!(
        a.ui().text(field).unwrap(),
        "",
        "the shell keeps no password"
    );
}

#[test]
fn s02_a_wrong_password_says_why_at_the_field_and_offers_typing_again() {
    let mut m = sample(false);
    m.status.net = Some(net_on());
    m.wifi.set_networks(vec![network(
        "KM-Office",
        WifiSecurity::Wpa2Personal,
        false,
    )]);
    let mut a = quick(Lang::En, m);
    tap(&mut a, &Click::ToggleMore(Toggle::Wifi));
    a.model.wifi.set_networks(vec![network(
        "KM-Office",
        WifiSecurity::Wpa2Personal,
        false,
    )]);
    rebuilt(&mut a);
    tap(&mut a, &Click::Network("KM-Office".into()));
    let field = a.built().wifi_password.unwrap();
    a.ui().set_text(field, "wrong-pass").unwrap();
    assert_eq!(tap(&mut a, &Click::WifiJoin).len(), 1);
    a.model
        .wifi
        .joined("KM-Office", Some(JoinOutcome::WrongPassword));
    rebuilt(&mut a);
    let text = said(&mut a);
    assert!(text.contains("Wrong password"), "{text}");
    assert!(text.contains("correct it and join again"), "{text}");
    // the way out: cancel back to the list, back to the tiles
    tap(&mut a, &Click::WifiCancel);
    assert!(a.model.wifi.joining.is_none() && a.model.quick.panel == Some(Panel::Wifi));
    tap(&mut a, &Click::PanelBack);
    assert_eq!(a.model.quick.panel, None);
}

#[test]
fn s03_the_connected_network_is_left_and_every_state_has_its_way_out() {
    let mut m = sample(false);
    m.status.net = Some(net_on());
    let mut a = quick(Lang::En, m);
    tap(&mut a, &Click::ToggleMore(Toggle::Wifi));
    let mut connected = network("KM-Office", WifiSecurity::Wpa2Personal, true);
    connected.connected = true;
    a.model.wifi.set_networks(vec![connected]);
    rebuilt(&mut a);
    assert_eq!(
        tap(&mut a, &Click::Network("KM-Office".into())),
        vec![Effect::WifiDisconnect]
    );
    // empty: search again
    a.model.wifi.set_networks(Vec::new());
    rebuilt(&mut a);
    assert!(said(&mut a).contains("No networks in range"));
    assert_eq!(tap(&mut a, &Click::WifiScan), vec![Effect::WifiScan]);
    // off: switch it on, right there
    let mut off = net_on();
    off.wifi_on = false;
    a.model.status.net = Some(off);
    a.model.quick.set(Toggle::Wifi, false);
    rebuilt(&mut a);
    assert_eq!(
        tap(&mut a, &Click::WifiOn),
        vec![Effect::Set(Toggle::Wifi, true)]
    );
    // no adapter: the way out is said, no dead button
    a.model.status.net = Some(NetState::default());
    rebuilt(&mut a);
    assert!(said(&mut a).contains("no Wi-Fi"));
    assert!(a.built().node(&Click::WifiOn).is_none());
    assert_eq!(
        tap(&mut a, &Click::WifiSettings),
        vec![Effect::Settings(Some("wifi"))]
    );
}

#[test]
fn s07_the_theme_tile_asks_ultar_look_and_shows_the_theme_in_effect() {
    let mut a = quick(Lang::Ar, sample(false));
    assert!(a.model.quick.is_on(Toggle::Dark), "the standard is dark");
    assert_eq!(
        tap(&mut a, &Click::Toggle(Toggle::Dark)),
        vec![Effect::Theme(ultar_look::Theme::Light)]
    );
    assert_eq!(
        tap(&mut a, &Click::Toggle(Toggle::Dark)),
        vec![Effect::Theme(ultar_look::Theme::Dark)]
    );
}

#[test]
fn s23_who_records_is_named_with_stop_and_the_marks_keep_their_place() {
    let mut m = sample(false);
    m.status.signs.set_camera(CameraUse::of(["camera"]));
    m.status.signs.mic = MicState {
        in_use: true,
        users: vec!["app.phone".into()],
    };
    m.windows = vec![Window {
        id: 7,
        app: "org.ultar.phone".into(),
        title: "Call".into(),
        minimized: false,
        focused: true,
        waiting: false,
    }];
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    // the status bar leaves the end free for the compositor's three slots
    assert!(ultar_mobile::view::bars::marks_room(&a.model) >= 48.0);
    tap(&mut a, &Click::Status);
    let text = said(&mut a);
    // the camera app is a system app of the phone: named in the language, never its id
    assert!(text.contains("Camera: Camera"), "{text}");
    assert!(text.contains("Microphone: Phone"), "{text}");
    assert!(!text.contains("org.ultar"), "never an id: {text}");
    // "Stop" closes the windows of the app that uses the microphone
    assert_eq!(
        tap(&mut a, &Click::StopSensor("phone".into())),
        vec![Effect::Window(7, WinAction::Close)]
    );
    // nobody records: no room, no section
    a.model.status.signs = Default::default();
    rebuilt(&mut a);
    assert_eq!(ultar_mobile::view::bars::marks_room(&a.model), 0.0);
    assert!(a
        .built()
        .node(&Click::StopSensor("camera".into()))
        .is_none());
}

/// A window that opened behind the app in front (nobody asked for it here): "recent apps" in
/// the navigation bar carries the mark and says it, until the person turned to it.
#[test]
fn a_window_that_waits_marks_the_recent_apps() {
    let window = |id, app: &str, waiting: bool| Window {
        id,
        app: app.into(),
        title: "x".into(),
        minimized: false,
        focused: !waiting,
        waiting,
    };
    let mut m = sample(false);
    m.windows = vec![
        window(8, "org.ultar.files", true),
        window(7, "org.ultar.phone", false),
    ];
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    let marked = |a: &mut MobileApp| {
        let node = a.built().node(&Click::Recents).expect("the button");
        match a.ui().widget(node) {
            Some(ultar_ui::widgets::Widget::IconButton(button)) => button.calls,
            other => panic!("no button: {other:?}"),
        }
    };
    assert!(marked(&mut a));
    assert!(said(&mut a).contains("Recent apps, a new window is waiting"));
    a.model.windows[0].waiting = false;
    rebuilt(&mut a);
    assert!(!marked(&mut a) && !said(&mut a).contains("is waiting"));
}

#[test]
fn s24_the_shield_shows_only_when_security_needs_the_person() {
    let mut m = sample(false);
    let mut a = app(Lang::En, ThemeKind::Dark, m.clone());
    assert!(!said(&mut a).contains("Security needs you"));
    m.status.signs.facts = Some(SecurityFacts {
        unsigned_allowed: Some(true),
        ..SecurityFacts::default()
    });
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    assert!(
        said(&mut a).contains("Security needs you"),
        "the shield's dot"
    );
    tap(&mut a, &Click::Status);
    assert_eq!(
        tap(&mut a, &Click::Security),
        vec![Effect::Settings(Some("security"))]
    );
}

#[test]
fn s14_s25_the_lock_screen_names_apps_and_claims_only_what_is_proven() {
    let mut m = sample(true);
    m.notes[1].app = "x.chat.foreign".into();
    let mut a = app(Lang::En, ThemeKind::Dark, m.clone());
    let text = said(&mut a);
    assert!(text.contains("Phone") && text.contains("An app"), "{text}");
    assert!(
        !text.contains("x.chat.foreign") && !text.contains("org.ultar"),
        "{text}"
    );
    assert!(!text.contains("Encrypted"), "nothing proven: no line");
    m.status.signs.facts = Some(SecurityFacts {
        encrypted: Some(true),
        ..SecurityFacts::default()
    });
    let mut a = app(Lang::En, ThemeKind::Dark, m.clone());
    assert!(
        !said(&mut a).contains("Encrypted"),
        "the start chain is not proven"
    );
    m.status.signs.facts = Some(SecurityFacts {
        encrypted: Some(true),
        boot_verified: Some(true),
        ..SecurityFacts::default()
    });
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    assert!(said(&mut a).contains("Encrypted · start chain checked"));
    // the emergency call is offered with a modem
    assert_eq!(tap(&mut a, &Click::Emergency), vec![Effect::Emergency]);
}

#[test]
fn b10_only_tiles_and_sliders_with_their_ability_are_shown() {
    let mut m = sample(false);
    m.hardware.bluetooth = false;
    m.hardware.modem = false;
    m.hardware.torch = false;
    m.hardware.brightness = false;
    let mut a = quick(Lang::En, m);
    for t in [
        Toggle::Bluetooth,
        Toggle::MobileData,
        Toggle::Torch,
        Toggle::Vpn,
    ] {
        assert!(a.built().node(&Click::Toggle(t)).is_none(), "{t:?}");
    }
    assert!(
        a.built().brightness.is_none(),
        "no panel brightness: no slider"
    );
    assert!(a.built().volume.is_some());
    // the volume says its value (B10)
    assert!(said(&mut a).contains("50%"));
}

#[test]
fn recent_apps_come_up_from_the_bottom_edge() {
    let mut a = app(Lang::Ar, ThemeKind::Dark, sample(false));
    a.swipe(Point::new(180.0, 750.0), Point::new(0.0, -200.0))
        .unwrap();
    assert_eq!(a.model.screen, Screen::Recents);
}
