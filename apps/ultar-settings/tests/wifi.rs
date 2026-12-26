//! Settings › Wi-Fi is a full page (plan UI-UMBAU B1, scenarios S01–S03, S05) with the same
//! Wi-Fi model as the desktop's quick settings (`ultar-netui`): choose a network, type its
//! password, the right `net.join` goes out and the page shows it connected; a wrong password
//! keeps the typed text and says so at the field; disconnect, forget, the radio switch and
//! "save and connect automatically"; without an adapter a way out to the cable and no dead
//! control.

mod common;

use common::*;
use ultar_bus::messages::net::{
    JoinOutcome, LinkKind, LinkState, NetLink, NetState, NetworkInfo, WifiSecurity,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::event::{Event, Key};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Point;

fn net(ssid: &str, signal: u8, security: WifiSecurity) -> NetworkInfo {
    NetworkInfo {
        ssid: ssid.into(),
        bssid: format!("aa:bb:cc:dd:ee:{signal:02x}"),
        signal_percent: signal,
        frequency_mhz: 2412,
        security,
        known: false,
        joinable: security != WifiSecurity::Wpa3Personal,
        connected: false,
    }
}

fn radio_on() -> NetState {
    NetState {
        wifi_present: true,
        wifi_on: true,
        networks_supported: true,
        wifi_link: Some(NetLink {
            name: "wlan0".into(),
            kind: LinkKind::Wifi,
            mac: "a4:b1:c1:00:11:22".into(),
            state: LinkState::NoCarrier,
            ..NetLink::default()
        }),
        ..NetState::default()
    }
}

/// A laptop with a Wi-Fi card: two networks around, none saved.
fn laptop() -> Shared {
    let world = board_world(1, false);
    {
        let mut w = world.borrow_mut();
        w.net = Some(radio_on());
        w.system.connect.networks = Some(vec![
            net("cafe", 40, WifiSecurity::Open),
            net("home", 70, WifiSecurity::Wpa2Personal),
            net("guest", 55, WifiSecurity::Wpa2Personal),
            net("lab", 20, WifiSecurity::Wpa3Personal),
        ]);
        w.system.connect.known = Some(Vec::new());
    }
    world
}

fn open(world: &Shared, area: &str) -> App {
    app(
        world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1024.0, 768.0),
        area,
    )
}

/// Every name and value (a row's second line) of the screen-reader tree, translated.
fn texts(app: &mut App) -> Vec<String> {
    app.ui
        .a11y_tree()
        .iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect()
}

fn shows(app: &mut App, part: &str) -> bool {
    texts(app).iter().any(|t| t.contains(part))
}

fn tr(key: &str) -> String {
    translator(Lang::En).t(key).into_owned()
}

fn node(app: &App, act: Act) -> ultar_ui::ui::NodeId {
    app.view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"))
}

/// Activates a control with the keyboard (focus + Space): also one below the fold.
fn press(app: &mut App, act: Act) {
    let n = node(app, act);
    app.ui.focus(n).expect("focus");
    key(app, Key::Space);
}

fn last(world: &Shared) -> String {
    log(world).last().cloned().unwrap_or_default()
}

/// The row of `ssid` among the networks shown below the connected one.
fn row_of(app: &App, ssid: &str) -> usize {
    let others = app.state.status.wifi.others();
    others
        .iter()
        .position(|n| n.ssid == ssid)
        .unwrap_or_else(|| panic!("{ssid} not listed"))
}

/// Clicks "Connect" of `ssid` and types `password` into the dialog.
fn choose(app: &mut App, ssid: &str, password: &str) {
    let row = row_of(app, ssid);
    press(app, Act::WifiJoin(row));
    let dialog = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(
        dialog,
        Some(DialogPurpose::WifiJoin),
        "the password is asked"
    );
    let field = app.view.dialog_fields[0];
    click(app, field);
    type_text(app, password);
}

fn ok(app: &mut App) {
    press(app, Act::DialogOk);
}

/// S01: choose a network, type the password, the right message goes out, the page shows it
/// connected - with the same name the bar shows.
#[test]
fn s01_choose_a_network_type_the_password_and_be_connected() {
    let world = laptop();
    let mut app = open(&world, "wifi");
    assert!(
        shows(&mut app, "home") && shows(&mut app, "cafe"),
        "{:?}",
        texts(&mut app)
    );
    choose(&mut app, "home", "geheim-123");
    ok(&mut app);
    assert_eq!(last(&world), "net.join home password=yes remember=true");
    let joins = world.borrow().system.connect.joins.clone();
    let secret = joins[0].1.as_ref().map(|s| s.expose().to_owned());
    assert_eq!(secret.as_deref(), Some("geheim-123"), "the typed password");
    assert!(
        !format!("{:?}", log(&world)).contains("geheim"),
        "never logged"
    );
    assert_eq!(app.state.dialog, None, "the dialog closed");
    assert!(
        app.view.node(Act::WifiDisconnect).is_some(),
        "connected on top"
    );
    assert!(shows(&mut app, "home"));
    // the bar takes its name from the same model and service state
    let net = world.borrow().net.clone();
    assert_eq!(
        ultar_netui::wifi_summary(net.as_ref()),
        ultar_netui::WifiSummary::Connected("home".into())
    );
    // an open network joins without asking
    let row = row_of(&app, "cafe");
    press(&mut app, Act::WifiJoin(row));
    assert_eq!(app.state.dialog, None, "no password asked");
    assert_eq!(last(&world), "net.join cafe password=no remember=true");
    // a network this release cannot join has no Connect (the row says why)
    let lab = row_of(&app, "lab");
    assert!(app.view.node(Act::WifiJoin(lab)).is_none());
}

/// S02: a wrong password - the reason at the field, the typed text stays, "type again" is the
/// way out; the second try sends what is in the field.
#[test]
fn s02_a_wrong_password_keeps_the_text_and_says_so_at_the_field() {
    let world = laptop();
    world.borrow_mut().system.connect.join_answer = Some(JoinOutcome::WrongPassword);
    let mut app = open(&world, "wifi");
    choose(&mut app, "home", "falsch-1");
    ok(&mut app);
    assert_eq!(last(&world), "net.join home password=yes remember=true");
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::WifiJoin), "the dialog stays");
    let field = app.view.dialog_fields[0];
    assert_eq!(app.ui.text(field).ok(), Some("falsch-1"), "the text stays");
    let error = app
        .ui
        .error(field)
        .map(|l| l.resolve(app.ui.translator()).into_owned());
    assert_eq!(
        error.as_deref(),
        Some(tr("app.settings.wifi.join.wrong_password").as_str())
    );
    assert!(
        texts(&mut app).contains(&tr("app.settings.wifi.join.again")),
        "the way out is named"
    );
    world.borrow_mut().system.connect.join_answer = None;
    ok(&mut app);
    let joins = world.borrow().system.connect.joins.clone();
    assert_eq!(joins.len(), 2);
    assert_eq!(joins[1].1.as_ref().map(|s| s.expose()), Some("falsch-1"));
    assert_eq!(app.state.dialog, None);
    assert!(app.view.node(Act::WifiDisconnect).is_some());
}

/// A double click on "Forget": the next saved network moves up under the pointer. The second
/// click does not forget it too, a later one does.
#[test]
fn a_second_click_on_forget_spares_the_network_that_moved_up() {
    let world = laptop();
    let known = vec!["cafe".into(), "home".into(), "office".into()];
    world.borrow_mut().system.connect.known = Some(known);
    let mut app = open(&world, "wifi");
    let forgotten = |world: &Shared| {
        let all = log(world);
        let forgot = all.iter().filter_map(|l| l.strip_prefix("net.forget "));
        forgot.map(str::to_owned).collect::<Vec<_>>()
    };
    let settle = |app: &mut App, s| {
        let rows = &mut app.state.status.lines.forget;
        rows.set_settle(std::time::Duration::from_secs(s));
    };
    settle(&mut app, 3600);
    press(&mut app, Act::WifiForget(0));
    press(&mut app, Act::WifiForget(0));
    assert_eq!(forgotten(&world), ["cafe"]);
    settle(&mut app, 0);
    press(&mut app, Act::WifiForget(0));
    assert_eq!(forgotten(&world), ["cafe", "home"]);
}

/// S03: disconnect, forget, the radio switch, "save and connect automatically".
#[test]
fn s03_disconnect_forget_radio_and_automatic_connection() {
    let world = laptop();
    {
        let mut w = world.borrow_mut();
        w.system.connect.known = Some(vec!["home".into(), "office".into()]);
        w.system.connect.networks.as_mut().unwrap()[1].known = true;
        w.system.connect.networks.as_mut().unwrap()[1].connected = true;
        let net = w.net.as_mut().unwrap();
        net.ssid = Some("home".into());
        net.wifi_link.as_mut().unwrap().state = LinkState::Connected;
    }
    let mut app = open(&world, "wifi");
    assert!(
        shows(&mut app, &tr("app.settings.wifi.saved")),
        "saved networks"
    );
    press(&mut app, Act::WifiDisconnect);
    assert_eq!(last(&world), "net.disconnect");
    assert!(
        app.view.node(Act::WifiDisconnect).is_none(),
        "nothing connected"
    );
    // the second saved network
    press(&mut app, Act::WifiForget(1));
    assert_eq!(last(&world), "net.forget office");
    assert!(
        app.view.node(Act::WifiForget(1)).is_none(),
        "one saved left"
    );
    // a saved network joins without asking
    let row = row_of(&app, "home");
    press(&mut app, Act::WifiJoin(row));
    assert_eq!(last(&world), "net.join home password=no remember=true");
    // automatic connection: "save" off in the password step
    choose(&mut app, "guest", "geheim-123");
    press(&mut app, Act::WifiRemember);
    ok(&mut app);
    assert_eq!(last(&world), "net.join guest password=yes remember=false");
    // the radio
    press(&mut app, Act::WifiRadio);
    assert_eq!(last(&world), "net.set_wifi false");
    assert!(
        shows(&mut app, &tr("app.settings.wifi.off")),
        "{:?}",
        texts(&mut app)
    );
    assert!(
        app.view.node(Act::WifiJoin(0)).is_none(),
        "no list while off"
    );
    press(&mut app, Act::WifiRadio);
    assert_eq!(last(&world), "net.set_wifi true");
    assert!(app.view.node(Act::WifiJoin(0)).is_some(), "the list again");
}

/// S05: without a Wi-Fi adapter the page says so and leads to the cable; no dead control.
/// Without the network service it says why.
#[test]
fn s05_no_adapter_leads_to_the_cable_and_shows_no_dead_control() {
    let world = laptop();
    {
        let mut w = world.borrow_mut();
        let n = w.net.as_mut().unwrap();
        n.wifi_present = false;
        n.wifi_link = None;
        n.networks_supported = false;
    }
    let mut app = open(&world, "wifi");
    assert!(shows(
        &mut app,
        &tr("app.settings.status.net.no_wifi_adapter")
    ));
    for dead in [Act::WifiRadio, Act::WifiRescan, Act::WifiJoin(0)] {
        assert!(app.view.node(dead).is_none(), "{dead:?} without adapter");
    }
    press(&mut app, Act::WifiWired);
    assert_eq!(app.state.area, index_of("network").unwrap(), "to the cable");
    // the service is not running
    world.borrow_mut().net = None;
    let mut app = open(&world, "wifi");
    assert!(shows(&mut app, &tr("app.settings.status.unavailable")));
    for dead in [Act::WifiRadio, Act::WifiRescan, Act::WifiWired] {
        assert!(app.view.node(dead).is_none(), "{dead:?} without service");
    }
    // no network around: said so, with "search again"
    let world = laptop();
    world.borrow_mut().system.connect.networks = Some(Vec::new());
    let mut app = open(&world, "wifi");
    assert!(shows(&mut app, &tr("app.settings.wifi.none")));
    let again = node(&app, Act::WifiRescan);
    world.borrow_mut().system.connect.networks = Some(vec![net("late", 50, WifiSecurity::Open)]);
    app.ui.focus(again).expect("focus");
    key(&mut app, Key::Space);
    assert!(
        app.view.node(Act::WifiJoin(0)).is_some(),
        "found on the second search"
    );
}

/// The Network page offers what the service can do for a cable: ask for an address again.
#[test]
fn the_network_page_renews_the_address_of_a_cable() {
    let world = laptop();
    world.borrow_mut().net.as_mut().unwrap().ethernet = vec![NetLink {
        name: "eth0".into(),
        state: LinkState::Connected,
        address: Some("192.168.100.50/24".into()),
        ..NetLink::default()
    }];
    let mut app = open(&world, "network");
    press(&mut app, Act::NetRenew(0));
    assert_eq!(last(&world), "net.set_ipv4 eth0 renew");
}

/// The search for networks takes seconds on a real card (~7 s at the device test): the page
/// shows that it searches and stays usable; the list comes with a later look.
#[test]
fn the_page_shows_the_search_and_the_list_follows() {
    let world = laptop();
    world.borrow_mut().system.connect.searching = true;
    let mut app = open(&world, "wifi");
    assert!(shows(&mut app, &tr("app.settings.wifi.searching")));
    assert!(app.view.node(Act::WifiJoin(0)).is_none());
    assert!(
        app.view.node(Act::WifiRadio).is_some(),
        "the switch works meanwhile"
    );
    world.borrow_mut().system.connect.searching = false;
    app.poll().expect("poll");
    assert!(
        app.view.node(Act::WifiJoin(0)).is_some(),
        "the list is there"
    );
}

/// N4 (device test .70): two cable ports, eth0 without cable and eth1 connected - the
/// connected one first in its own card (name, speed, address), the other quietly below.
#[test]
fn several_cable_ports_are_shown_apart_connected_first() {
    let world = laptop();
    world.borrow_mut().net.as_mut().unwrap().ethernet = vec![
        NetLink {
            name: "eth0".into(),
            mac: "00:11:22:33:44:00".into(),
            state: LinkState::NoCarrier,
            ..NetLink::default()
        },
        NetLink {
            name: "eth1".into(),
            mac: "00:11:22:33:44:01".into(),
            state: LinkState::Connected,
            speed_mbit: Some(100),
            address: Some("192.168.100.70/24".into()),
            ..NetLink::default()
        },
    ];
    let mut app = open(&world, "network");
    let t = texts(&mut app);
    let at = |s: &str| {
        t.iter()
            .position(|x| x.contains(s))
            .unwrap_or_else(|| panic!("{s} not shown: {t:?}"))
    };
    assert!(at("eth1") < at("eth0"), "the connected port first: {t:?}");
    assert!(at("100 Mbit/s") < at("eth0"));
    assert!(at("192.168.100.70/24") < at(&tr("app.settings.net.others")));
    assert!(at(&tr("app.settings.net.others")) < at("eth0"));
    assert!(t.contains(&tr("app.settings.status.net.no_cable")));
    assert!(app.view.node(Act::NetRenew(1)).is_some(), "renew of eth1");
    assert!(
        app.view.node(Act::NetRenew(0)).is_none(),
        "none without cable"
    );
}

/// Saved: cafe, home and office. The names forgotten so far.
fn saved_and_searching(searching: bool) -> Shared {
    let world = laptop();
    {
        let mut w = world.borrow_mut();
        let known = ["cafe", "home", "office"].map(str::to_owned);
        w.system.connect.known = Some(known.to_vec());
        w.system.connect.searching = searching;
    }
    world
}

fn forgotten(world: &Shared) -> Vec<String> {
    let all = log(world);
    let forgot = all.iter().filter_map(|l| l.strip_prefix("net.forget "));
    forgot.map(str::to_owned).collect()
}

/// How long the page has to stand before a click counts whatever it hits.
fn settle(app: &mut App, seconds: u64) {
    let rows = &mut app.state.status.lines.forget;
    rows.set_settle(std::time::Duration::from_secs(seconds));
}

fn forget_of(app: &mut App, ssid: &str) -> Point {
    let known = &app.state.status.wifi.known;
    let row = known.iter().position(|k| k == ssid).expect("saved");
    let button = node(app, Act::WifiForget(row));
    center(app, button)
}

/// The mouse goes to the button of `act`, scrolled to first.
fn point(app: &mut App, act: Act) -> Point {
    let button = node(app, act);
    app.ui.scroll_into_view(button).expect("scroll");
    let pos = center(app, button);
    app.handle(Event::PointerMove { pos }).expect("move");
    pos
}

/// "Search again" is pressed; what it finds is not there yet.
fn search_again(app: &mut App, world: &Shared) {
    world.borrow_mut().system.connect.searching = true;
    press(app, Act::WifiRescan);
}

/// The search is over, the page takes what it found.
fn found(app: &mut App, world: &Shared, networks: Vec<NetworkInfo>) {
    {
        let connect = &mut world.borrow_mut().system.connect;
        (connect.networks, connect.searching) = (Some(networks), false);
    }
    app.poll().expect("poll");
}

/// N-167 (G1, twice on 25 December 2026): the search finds networks while the mouse is on its way
/// to "Forget" of a saved one below. The button stays under it, also in a window that the page did
/// not fill, and through the next search.
#[test]
fn what_the_mouse_lies_on_stays_under_it_when_networks_are_found() {
    // two more are found then, one is gone
    let around = |ssid: &str, signal| net(ssid, signal, WifiSecurity::Wpa2Personal);
    let near = [
        ("near", 90),
        ("home", 70),
        ("yard", 60),
        ("guest", 55),
        ("lab", 20),
    ];
    let near = near.map(|(ssid, signal)| around(ssid, signal)).to_vec();
    // a window the page is too long for, and one with room below it
    for height in [768.0, 1600.0] {
        let world = saved_and_searching(true);
        let size = content_size(1024.0, height);
        let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "wifi");
        let at = point(&mut app, Act::WifiForget(2));
        let first = world.borrow().system.connect.networks.clone().unwrap();
        found(&mut app, &world, first);
        assert!(app.view.node(Act::WifiJoin(2)).is_some(), "more rows");
        assert_eq!(forget_of(&mut app, "office"), at);
        search_again(&mut app, &world);
        let at = point(&mut app, Act::WifiForget(2));
        found(&mut app, &world, near.clone());
        assert!(app.view.node(Act::WifiJoin(4)).is_some());
        assert_eq!(forget_of(&mut app, "office"), at);
        settle(&mut app, 3600);
        click_at(&mut app, at);
        assert_eq!(forgotten(&world), ["office"]);
    }
}

/// The same for "Connect": the network under the mouse, not the row it was in.
#[test]
fn connect_stays_with_its_network_when_a_stronger_one_is_found() {
    let world = saved_and_searching(false);
    let mut app = open(&world, "wifi");
    let of = |app: &mut App, ssid: &str| {
        let button = node(app, Act::WifiJoin(row_of(app, ssid)));
        center(app, button)
    };
    let mut networks = world.borrow().system.connect.networks.clone().unwrap();
    let fewer = networks.clone();
    networks.push(net("near", 90, WifiSecurity::Wpa2Personal));
    search_again(&mut app, &world);
    let guest = Act::WifiJoin(row_of(&app, "guest"));
    let at = point(&mut app, guest);
    found(&mut app, &world, networks);
    assert_eq!(of(&mut app, "guest"), at);
    click_at(&mut app, at);
    let asked = |app: &App| {
        app.state
            .status
            .wifi
            .joining
            .as_ref()
            .map(|j| j.ssid.clone())
    };
    assert_eq!(asked(&app).as_deref(), Some("guest"));
    // the keyboard stays with the network too
    press(&mut app, Act::DialogCancel);
    search_again(&mut app, &world);
    let button = node(&app, Act::WifiJoin(row_of(&app, "guest")));
    app.ui.focus(button).expect("focus");
    found(&mut app, &world, fewer);
    key(&mut app, Key::Space);
    assert_eq!(asked(&app).as_deref(), Some("guest"));
}

/// A finger has no place on the page before it comes down: what stands under it for less than half
/// a second was not aimed at.
#[test]
fn a_tap_right_after_the_page_moved_does_nothing() {
    let world = saved_and_searching(true);
    let mut app = open(&world, "wifi");
    settle(&mut app, 3600);
    world.borrow_mut().system.connect.searching = false;
    app.poll().expect("poll");
    let all = [Act::WifiForget(0), Act::WifiJoin(1), Act::WifiAuto(1)];
    let calls = log(&world).len();
    for act in all {
        let button = node(&app, act);
        click(&mut app, button);
        assert!(app.state.dialog.is_none());
    }
    assert_eq!(log(&world).len(), calls, "{:?}", log(&world));
    settle(&mut app, 0);
    let button = node(&app, Act::WifiForget(0));
    click(&mut app, button);
    assert_eq!(forgotten(&world), ["cafe"]);
}

/// "Forget", "Disconnect" and "Search again" keep the networks on the page until the new list is
/// there; the button shows that it searches.
#[test]
fn a_new_search_does_not_empty_the_page() {
    let world = saved_and_searching(false);
    let mut app = open(&world, "wifi");
    let known = |app: &App| app.state.status.wifi.others()[row_of(app, "cafe")].known;
    world.borrow_mut().system.connect.searching = true;
    press(&mut app, Act::WifiForget(0));
    assert_eq!(forgotten(&world), ["cafe"]);
    assert!(!known(&app), "said at once");
    assert!(!shows(&mut app, &tr("app.settings.wifi.searching")));
    let searches = |app: &App| {
        let again = node(app, Act::WifiRescan);
        app.ui.a11y_node(again).expect("button").state.busy
    };
    assert!(searches(&app));
    let more = net("near", 90, WifiSecurity::Wpa2Personal);
    (world.borrow_mut().system.connect.networks.as_mut().unwrap()).push(more);
    world.borrow_mut().system.connect.searching = false;
    app.poll().expect("poll");
    assert_eq!(app.state.status.wifi.others().len(), 5);
    assert!(!searches(&app));
}
