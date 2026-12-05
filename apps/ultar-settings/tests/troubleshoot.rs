//! The problem solver (UI plan L4, L6b; S18): "Solve a problem" at the end of the Wi-Fi,
//! Network, Sound, Bluetooth and Displays pages; the checks come from what the services
//! report, the first failing one is the cause with its fix; a fix that switches a radio asks
//! first, then calls the service and checks again; back and breadcrumb lead to the area.

mod common;

use common::living::*;
use common::*;
use ultar_bus::messages::net::NetState;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, AREAS};
use ultar_settings::service::fake::Shared;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::troubleshoot::{run, Verdict};
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn solver(world: &Shared, area: &str) -> App {
    let mut app = app(
        world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        area,
    );
    activate(&mut app, Act::Troubleshoot);
    assert_eq!(app.state.sub, SubPage::Troubleshoot);
    app
}

fn verdicts(app: &App) -> Vec<(&'static str, Verdict)> {
    let id = AREAS[app.state.area].id;
    run(&app.state, id)
        .expect("checks")
        .iter()
        .map(|s| (s.id, s.verdict))
        .collect()
}

/// S18: the Wi-Fi radio is off – the solver names the cause, turns it on after "Yes", and
/// every check passes afterwards.
#[test]
fn s18_wifi_off_is_found_and_turned_on_after_confirmation() {
    let world = living_world();
    world.borrow_mut().net = Some(NetState {
        wifi_on: false,
        ssid: None,
        signal_percent: None,
        ..online()
    });
    let mut app = solver(&world, "wifi");
    assert_eq!(
        verdicts(&app),
        [
            ("adapter", Verdict::Ok),
            ("radio", Verdict::Problem),
            ("network", Verdict::Waits),
            ("address", Verdict::Waits),
            ("internet", Verdict::Waits),
        ]
    );
    let fix = app.view.node(Act::FixStep(1)).expect("Turn Wi-Fi on");
    assert!(
        app.view.node(Act::FixStep(2)).is_none(),
        "only the cause has a fix"
    );
    click(&mut app, fix);
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::Fix),
        "asks first"
    );
    assert!(!log(&world).iter().any(|l| l.starts_with("net.set_wifi")));
    // "No": nothing happens
    let cancel = app.view.node(Act::DialogCancel).expect("cancel");
    click(&mut app, cancel);
    assert!(!log(&world).iter().any(|l| l.starts_with("net.set_wifi")));
    // "Yes": the radio is turned on (the service joins the saved network by itself)
    let fix = app.view.node(Act::FixStep(1)).expect("Turn Wi-Fi on");
    click(&mut app, fix);
    let ok = app.view.node(Act::DialogOk).expect("yes");
    click(&mut app, ok);
    assert!(
        log(&world).iter().any(|l| l == "net.set_wifi true"),
        "{:?}",
        log(&world)
    );
    world.borrow_mut().net = Some(online());
    app.poll().expect("poll");
    assert!(verdicts(&app).iter().all(|(_, v)| *v == Verdict::Ok));
    assert!(
        app.view.node(Act::FixStep(1)).is_none(),
        "nothing left to fix"
    );
}

#[test]
fn no_address_is_asked_for_again() {
    let world = living_world();
    let mut net = online();
    if let Some(l) = net.wifi_link.as_mut() {
        l.address = None;
    }
    world.borrow_mut().net = Some(net);
    let mut app = solver(&world, "wifi");
    assert!(verdicts(&app).contains(&("address", Verdict::Problem)));
    let fix = app
        .view
        .node(Act::FixStep(3))
        .expect("Ask for a new address");
    click(&mut app, fix);
    let ok = app.view.node(Act::DialogOk).expect("yes");
    click(&mut app, ok);
    assert!(log(&world).iter().any(|l| l == "net.set_ipv4 wlan0 renew"));
}

#[test]
fn muted_sound_is_unmuted_at_once() {
    let world = living_world();
    world.borrow_mut().audio = Some(ultar_bus::messages::audio::AudioState {
        muted: true,
        ..speakers()
    });
    let mut app = solver(&world, "sound");
    assert!(verdicts(&app).contains(&("muted", Verdict::Problem)));
    let fix = app.view.node(Act::FixStep(2)).expect("Unmute");
    click(&mut app, fix);
    assert!(app.state.dialog.is_none(), "reversible: no question");
    assert!(log(&world).iter().any(|l| l == "audio.set_mute false"));
    assert!(verdicts(&app).iter().all(|(_, v)| *v == Verdict::Ok));
}

#[test]
fn bluetooth_off_is_turned_on_after_confirmation() {
    let world = living_world();
    if let Some(b) = world.borrow_mut().bluetooth.as_mut() {
        b.on = false;
        b.connected = 0;
    }
    let mut app = solver(&world, "bluetooth");
    assert!(verdicts(&app).contains(&("radio", Verdict::Problem)));
    let fix = app.view.node(Act::FixStep(2)).expect("Turn Bluetooth on");
    click(&mut app, fix);
    let ok = app.view.node(Act::DialogOk).expect("yes");
    click(&mut app, ok);
    assert!(log(&world).iter().any(|l| l == "bluetooth.set true"));
    assert!(
        verdicts(&app).contains(&("device", Verdict::Problem)),
        "next: pair"
    );
}

#[test]
fn a_dark_display_is_made_brighter() {
    let world = living_world();
    {
        let mut w = world.borrow_mut();
        let items = w
            .panels
            .iter_mut()
            .flatten()
            .flat_map(|p| p.items.iter_mut());
        for item in items.filter(|i| i.key == format!("display.{INTERNAL}.brightness")) {
            item.value = ultar_bus::messages::settings::SettingValue::Integer(3);
        }
    }
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "displays",
    );
    activate(&mut app, Act::Troubleshoot);
    assert_eq!(
        verdicts(&app),
        [
            ("found", Verdict::Ok),
            ("mode", Verdict::Ok),
            ("brightness", Verdict::Problem),
        ]
    );
    let fix = app
        .view
        .node(Act::FixStep(2))
        .expect("Set the brightness to half");
    click(&mut app, fix);
    let set = format!("settings.set display.{INTERNAL}.brightness=Integer(50)");
    assert!(log(&world).contains(&set), "{:?}", log(&world));
    assert!(verdicts(&app).iter().all(|(_, v)| *v == Verdict::Ok));
}

#[test]
fn without_its_service_the_solver_says_so_and_back_leads_to_the_area() {
    let world = board_world(1, true);
    let mut app = solver(&world, "sound");
    let tr = app.ui.translator().clone();
    let said = app
        .ui
        .a11y_tree()
        .iter()
        .filter_map(|n| n.name.clone())
        .any(|l| l.resolve(&tr) == tr.t("app.settings.fix.no_service"));
    assert!(said);
    // the breadcrumb: the area
    let crumb = app.view.node(Act::Crumb(1)).expect("the area");
    click(&mut app, crumb);
    assert_eq!(app.state.sub, SubPage::None);
    assert_eq!(app.state.area, index_of("sound").unwrap());
    // Escape on the solver: one level up as well
    let mut app = solver(&world, "sound");
    key(&mut app, Key::Escape);
    assert_eq!(app.state.sub, SubPage::None);
    // the start page through the first crumb
    let mut app = solver(&world, "sound");
    let home = app.view.node(Act::Crumb(0)).expect("home");
    click(&mut app, home);
    assert_eq!(AREAS[app.state.area].id, "home");
}

#[test]
fn only_the_areas_with_a_solver_offer_it() {
    let world = living_world();
    for area in ["keyboard", "appearance", "home", "history"] {
        let app = app(
            &world,
            Lang::En,
            ThemeKind::Dark,
            content_size(1440.0, 900.0),
            area,
        );
        assert!(app.view.node(Act::Troubleshoot).is_none(), "{area}");
    }
}
