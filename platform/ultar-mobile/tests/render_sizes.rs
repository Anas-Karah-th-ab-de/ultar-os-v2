//! The phone shell's new parts on two phone sizes (360 × 780, 412 × 915), Arabic and English,
//! dark and light (UI plan §6 stage 2): the home screen with the search on top, the quick
//! settings with who records and the shield, the Wi-Fi list in its states and the password
//! step with its error, the lock screen with its security line. Nothing leaves the screen,
//! no key stays untranslated, no raw app id is shown; PNGs with `ULTAR_MOBILE_OUT`.

mod common;

use common::*;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::net::{JoinOutcome, NetLink, NetState, NetworkInfo, WifiSecurity};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::sensor::CameraUse;
use ultar_mobile::model::{Mobile, Panel, Screen};
use ultar_mobile::{look, Look, MobileApp};
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

const SIZES: [(f32, f32); 2] = [(360.0, 780.0), (412.0, 915.0)];

fn net() -> NetState {
    NetState {
        wifi_present: true,
        wifi_on: true,
        airplane_possible: true,
        networks_supported: true,
        ssid: Some("KM-Office".into()),
        wifi_link: Some(NetLink::default()),
        ..NetState::default()
    }
}

fn networks() -> Vec<NetworkInfo> {
    let n = |ssid: &str, security, known, connected| NetworkInfo {
        ssid: ssid.into(),
        bssid: String::new(),
        signal_percent: 64,
        frequency_mhz: 5180,
        security,
        known,
        joinable: true,
        connected,
    };
    vec![
        n("KM-Office", WifiSecurity::Wpa2Personal, true, true),
        n("Cafe Idlib", WifiSecurity::Open, false, false),
        n("Home-5G", WifiSecurity::Wpa3Personal, false, false),
    ]
}

/// The states shown, by name.
fn states() -> Vec<(&'static str, Mobile)> {
    let mut out = Vec::new();
    let home = sample(false);
    out.push(("home", home.clone()));
    let mut quick = home.clone();
    quick.go(Screen::Quick);
    quick.status.signs.set_camera(CameraUse::of(["camera"]));
    quick.status.signs.mic = MicState {
        in_use: true,
        users: vec!["app.phone".into()],
    };
    quick.status.signs.facts = Some(SecurityFacts {
        unsigned_allowed: Some(true),
        ..SecurityFacts::default()
    });
    out.push(("quick-signs", quick.clone()));
    let mut list = home.clone();
    list.go(Screen::Quick);
    list.status.net = Some(net());
    list.quick.panel = Some(Panel::Wifi);
    out.push(("wifi-loading", list.clone()));
    list.wifi.set_networks(Vec::new());
    out.push(("wifi-empty", list.clone()));
    list.wifi.set_networks(networks());
    out.push(("wifi-ready", list.clone()));
    let mut off = list.clone();
    off.status.net = Some(NetState {
        wifi_on: false,
        ..net()
    });
    out.push(("wifi-off", off));
    let mut none = list.clone();
    none.status.net = Some(NetState::default());
    out.push(("wifi-no-adapter", none));
    let mut join = list.clone();
    join.wifi
        .ask_password("Home-5G", WifiSecurity::Wpa3Personal);
    join.wifi.begin_join(true);
    join.wifi
        .joined("Home-5G", Some(JoinOutcome::WrongPassword));
    out.push(("wifi-join-error", join));
    let mut lock = sample(true);
    lock.status.signs.facts = Some(SecurityFacts {
        encrypted: Some(true),
        boot_verified: Some(true),
        ..SecurityFacts::default()
    });
    out.push(("lock-secure", lock));
    out
}

fn problems_of(a: &mut MobileApp, name: &str, out: &mut Vec<String>) {
    a.ui().layout();
    let tree = a.ui().a11y_tree();
    let tr = a.ui().translator().clone();
    let size = a.ui().size();
    for node in &tree {
        let text = node.describe(&tr);
        if text.contains("mobile.") {
            out.push(format!("{name}: untranslated {text}"));
        }
        if text.contains("org.ultar.") {
            out.push(format!("{name}: raw id {text}"));
        }
        let r = node.rect;
        if !(r.x >= -0.5 && r.right() <= size.w + 0.5) {
            out.push(format!("{name}: {text:?} outside the screen: {r:?}"));
        }
    }
}

#[test]
fn the_new_parts_fit_both_phone_sizes_in_both_languages_and_themes() {
    let mut problems = Vec::new();
    for (w, h) in SIZES {
        for lang in [Lang::Ar, Lang::En] {
            for theme in [ThemeKind::Dark, ThemeKind::Light] {
                for (state, m) in states() {
                    let look = Look::phone(lang, theme);
                    let mut a = MobileApp::new(look, Size::new(w, h), m).unwrap();
                    let name = format!("{state}-{w}x{h}-{}-{theme:?}", lang.code()).to_lowercase();
                    dump(&mut a, &name);
                    problems_of(&mut a, &name, &mut problems);
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn german_builds_too() {
    let mut problems = Vec::new();
    for (state, m) in states() {
        let look = Look::phone(Lang::De, ThemeKind::Dark);
        let mut a = MobileApp::new(look, Size::new(360.0, 780.0), m).unwrap();
        problems_of(&mut a, state, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The same with the largest text of the shell and in high contrast.
#[test]
fn the_parts_fit_with_large_text_in_high_contrast() {
    let mut problems = Vec::new();
    for (w, h) in SIZES {
        for lang in [Lang::Ar, Lang::De, Lang::En] {
            for (state, m) in states() {
                let mut look = Look::phone(lang, ThemeKind::Dark);
                (look.text_scale, look.high_contrast) = (look::MOST_TEXT, true);
                let mut a = MobileApp::new(look, Size::new(w, h), m).unwrap();
                let env = *a.ui().env();
                assert!(env.high_contrast && (env.text_scale - look::MOST_TEXT).abs() < 0.001);
                let name = format!("{state}-{w}x{h}-{}-large", lang.code()).to_lowercase();
                dump(&mut a, &name);
                problems_of(&mut a, &name, &mut problems);
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
