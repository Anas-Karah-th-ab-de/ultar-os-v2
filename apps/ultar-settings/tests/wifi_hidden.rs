//! Settings › Wi-Fi, the parts the network service now offers (plan UI-UMBAU B1, S03): a
//! hidden network added by name (`net.join_hidden`), "connect automatically" per saved
//! network (`net.set_auto_connect`), and a join that runs while the window stays usable.

mod common;

use common::*;
use ultar_bus::messages::net::{
    JoinOutcome, LinkKind, LinkState, NetLink, NetState, NetworkInfo, WifiSecurity,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn net(ssid: &str, signal: u8, security: WifiSecurity) -> NetworkInfo {
    NetworkInfo {
        ssid: ssid.into(),
        bssid: format!("aa:bb:cc:dd:ee:{signal:02x}"),
        signal_percent: signal,
        frequency_mhz: 2412,
        security,
        known: false,
        joinable: true,
        connected: false,
    }
}

fn laptop() -> Shared {
    let world = board_world(1, false);
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            wifi_present: true,
            wifi_on: true,
            networks_supported: true,
            wifi_link: Some(NetLink {
                name: "wlan0".into(),
                kind: LinkKind::Wifi,
                state: LinkState::NoCarrier,
                ..NetLink::default()
            }),
            ..NetState::default()
        });
        w.system.connect.networks = Some(vec![
            net("cafe", 40, WifiSecurity::Open),
            net("home", 70, WifiSecurity::Wpa2Personal),
        ]);
        w.system.connect.known = Some(Vec::new());
    }
    world
}

fn open(world: &Shared) -> App {
    app(
        world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1024.0, 768.0),
        "wifi",
    )
}

fn node(app: &App, act: Act) -> ultar_ui::ui::NodeId {
    app.view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"))
}

fn press(app: &mut App, act: Act) {
    let n = node(app, act);
    app.ui.focus(n).expect("focus");
    key(app, Key::Space);
}

fn last(world: &Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

fn error_at(app: &App, field: usize) -> Option<String> {
    let f = app.view.dialog_fields[field];
    app.ui
        .error(f)
        .map(|l| l.resolve(app.ui.translator()).into_owned())
}

/// The control says it is busy (a join runs).
fn busy(app: &mut App, node: ultar_ui::ui::NodeId) -> bool {
    let tree = app.ui.a11y_tree();
    tree.iter()
        .any(|n| n.id == node && n.part.is_none() && n.state.busy)
}

fn tr(key: &str) -> String {
    translator(Lang::En).t(key).into_owned()
}

fn type_into(app: &mut App, field: usize, text: &str) {
    let f = app.view.dialog_fields[field];
    click(app, f);
    type_text(app, text);
}

/// S03: a hidden network - the name and the password are asked for at their fields, the
/// security is chosen, and one `net.join_hidden` goes out; a name not found is said at the
/// name, the typed texts stay.
#[test]
fn s03_a_hidden_network_is_added_by_name() {
    let world = laptop();
    world.borrow_mut().system.connect.join_answer = Some(JoinOutcome::NotFound);
    let mut app = open(&world);
    press(&mut app, Act::WifiHidden);
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::WifiHidden));
    // nothing typed: the name is asked for, nothing is sent
    press(&mut app, Act::DialogOk);
    assert_eq!(
        error_at(&app, 0),
        Some(tr("app.settings.wifi.hidden.name_error"))
    );
    type_into(&mut app, 0, "attic");
    press(&mut app, Act::DialogOk);
    assert_eq!(error_at(&app, 1), Some(tr("app.settings.wifi.join.empty")));
    assert!(!last(&world).starts_with("net.join"), "nothing sent yet");
    type_into(&mut app, 1, "attic-password");
    press(&mut app, Act::DialogOk);
    assert_eq!(
        last(&world),
        "net.join_hidden attic Wpa2Personal password=yes remember=true"
    );
    let joins = world.borrow().system.connect.joins.clone();
    assert_eq!(
        joins[0].1.as_ref().map(|s| s.expose()),
        Some("attic-password")
    );
    // not found: said at the name, the texts stay, the dialog stays
    assert_eq!(
        error_at(&app, 0),
        Some(tr("app.settings.wifi.join.not_found"))
    );
    let name = app
        .ui
        .text(app.view.dialog_fields[0])
        .ok()
        .map(str::to_owned);
    assert_eq!(name.as_deref(), Some("attic"));
    assert!(app.state.dialog.is_some());
    // WPA3 chosen, found this time: connected, the dialog closes
    world.borrow_mut().system.connect.join_answer = None;
    let select = node(&app, Act::WifiHiddenSecurity);
    click(&mut app, select);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    press(&mut app, Act::DialogOk);
    assert_eq!(
        last(&world),
        "net.join_hidden attic Wpa3Personal password=yes remember=true"
    );
    assert_eq!(app.state.dialog, None);
    assert!(!format!("{:?}", log(&world)).contains("attic-password"));
}

/// S03: "connect automatically" of a saved network - off and on again, one call each, and
/// the page shows what the service says.
#[test]
fn s03_automatic_connection_per_saved_network() {
    let world = laptop();
    world.borrow_mut().system.connect.known = Some(vec!["home".into(), "office".into()]);
    let mut app = open(&world);
    let auto = node(&app, Act::WifiAuto(1));
    assert!(app.ui.is_on(auto).unwrap(), "automatic by default");
    press(&mut app, Act::WifiAuto(1));
    assert_eq!(last(&world), "net.set_auto_connect office false");
    assert_eq!(
        world.borrow().system.connect.manual,
        vec!["office".to_string()]
    );
    let auto = node(&app, Act::WifiAuto(1));
    assert!(!app.ui.is_on(auto).unwrap(), "the page follows the service");
    press(&mut app, Act::WifiAuto(1));
    assert_eq!(last(&world), "net.set_auto_connect office true");
    assert!(world.borrow().system.connect.manual.is_empty());
}

/// A join takes seconds: the window stays usable (the radio switch, a new search), the
/// Connect button shows that it works, and the answer comes at a later look.
#[test]
fn a_join_runs_while_the_window_stays_usable() {
    let world = laptop();
    world.borrow_mut().system.connect.join_running = true;
    let mut app = open(&world);
    let row = app
        .state
        .status
        .wifi
        .others()
        .iter()
        .position(|n| n.ssid == "home")
        .unwrap();
    press(&mut app, Act::WifiJoin(row));
    type_into(&mut app, 0, "geheim-123");
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "net.join home password=yes remember=true");
    let ok = node(&app, Act::DialogOk);
    assert!(busy(&mut app, ok), "the button shows the join");
    assert!(app.state.dialog.is_some(), "the dialog waits");
    app.poll().expect("poll");
    assert!(app.state.dialog.is_some(), "still running");
    // a second Connect while it runs sends nothing
    let calls = log(&world).len();
    press(&mut app, Act::DialogOk);
    assert_eq!(log(&world).len(), calls);
    // the answer
    world.borrow_mut().system.connect.join_running = false;
    app.poll().expect("poll");
    assert_eq!(app.state.dialog, None, "connected: the dialog closed");
    assert!(app.view.node(Act::WifiDisconnect).is_some());
    // a direct join (open network) runs the same way and the page is usable meanwhile
    world.borrow_mut().system.connect.join_running = true;
    let cafe = app
        .state
        .status
        .wifi
        .others()
        .iter()
        .position(|n| n.ssid == "cafe")
        .unwrap();
    press(&mut app, Act::WifiJoin(cafe));
    assert_eq!(last(&world), "net.join cafe password=no remember=true");
    let button = node(&app, Act::WifiJoin(cafe));
    assert!(busy(&mut app, button));
    press(&mut app, Act::WifiRadio);
    assert_eq!(last(&world), "net.set_wifi false", "usable meanwhile");
}
