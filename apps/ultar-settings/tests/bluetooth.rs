//! Settings › Bluetooth with a usable controller: the list follows a running search
//! (`devices_revision`), a busy bar while searching, a found device pairs on click, and a
//! search without result says so; the radio switch turns Bluetooth off and on.

mod common;

use common::*;
use ultar_bus::messages::bluetooth::{BluetoothState, Device, DeviceKind};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::App;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::tokens::ThemeKind;

fn found(id: &str, name: &str, rssi: i8) -> Device {
    Device {
        id: id.into(),
        name: name.into(),
        connected: false,
        battery_percent: None,
        paired: false,
        kind: DeviceKind::Other,
        rssi: Some(rssi),
        le: true,
        input: false,
        audio_unsupported: false,
    }
}

fn state(scanning: bool, revision: u32, found: u16) -> BluetoothState {
    BluetoothState {
        present: true,
        on: true,
        devices_supported: true,
        scanning,
        found,
        devices_revision: revision,
        ..BluetoothState::default()
    }
}

/// Every widget of the window as text (keys and data), in tree order.
fn shown(app: &App) -> String {
    let mut out = String::new();
    let mut stack = vec![app.ui.root()];
    while let Some(n) = stack.pop() {
        if let Some(w) = app.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(app.ui.children(n).iter().rev());
    }
    out
}

#[test]
fn the_list_follows_a_search_and_pairs_a_found_device() {
    let world = board_world(1, true);
    world.borrow_mut().bluetooth = Some(state(true, 1, 0));
    world.borrow_mut().bt_devices = Some(vec![]);
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "bluetooth",
    );
    let text = shown(&app);
    assert!(text.contains("Progress"), "busy bar while searching");
    assert!(text.contains("app.settings.bt.searching"));
    assert!(app.view.node(Act::BtScan).is_some(), "the search switch");

    // the service found devices: the next poll shows them, named first, else in its order, also
    // when another one is louder just now
    world.borrow_mut().bt_devices = Some(vec![
        found("C0:BB:AA:00:00:D4/r", "", -50),
        found("C0:BB:AA:00:00:C3/r", "BT-Maus", -60),
        found("11:22:33:44:55:B2", "BT-Tastatur", -40),
    ]);
    world.borrow_mut().bluetooth = Some(state(true, 2, 3));
    app.poll().unwrap();
    let text = shown(&app);
    let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} not shown"));
    assert!(at("BT-Maus") < at("BT-Tastatur"));
    assert!(
        at("BT-Tastatur") < at("C0:BB:AA:00:00:D4/r"),
        "nameless by address, last"
    );
    let first = app.view.node(Act::BtPair(0)).expect("rows are clickable");
    click(&mut app, first);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.pair C0:BB:AA:00:00:C3/r")
    );

    // the search ended without anything: said so
    world.borrow_mut().bt_devices = Some(vec![]);
    world.borrow_mut().bluetooth = Some(state(false, 3, 0));
    app.poll().unwrap();
    let text = shown(&app);
    assert!(text.contains("app.settings.bt.not_found"), "{text}");
    assert!(!text.contains("Progress"));
    let switch = app.view.node(Act::BtScan).unwrap();
    click(&mut app, switch);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.scan true")
    );
}

/// While a search runs the list is new at every look; with the mouse button down the page stays,
/// and the release is a click on the device the person pressed on.
#[test]
fn a_click_holds_while_the_search_brings_a_nearer_device() {
    let world = board_world(1, true);
    world.borrow_mut().bluetooth = Some(state(true, 1, 1));
    world.borrow_mut().bt_devices = Some(vec![found("11:22:33:44:55:B2", "BT-Tastatur", -70)]);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "bluetooth");
    let row = app.view.node(Act::BtPair(0)).expect("the keyboard");
    app.ui.scroll_into_view(row).unwrap();
    let pos = center(&mut app, row);
    let button = PointerButton::Primary;
    app.handle(Event::PointerDown { pos, button }).unwrap();
    let nearer = found("C0:BB:AA:00:00:C3/r", "BT-Maus", -40);
    world.borrow_mut().bt_devices.as_mut().unwrap().push(nearer);
    world.borrow_mut().bluetooth = Some(state(true, 2, 2));
    app.poll().unwrap();
    app.handle(Event::PointerUp { pos, button }).unwrap();
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.pair 11:22:33:44:55:B2")
    );
    app.poll().unwrap();
    assert!(shown(&app).contains("BT-Maus"), "then the list goes on");
}

/// N5 (device test .70): the page lists the devices and works with them - a paired device
/// connects and disconnects on click and can be removed; while a search runs the list is
/// read on every look, also when the stack does not raise the revision.
#[test]
fn paired_devices_connect_disconnect_and_are_removed() {
    let world = board_world(1, true);
    let mut paired = found("11:22:33:44:55:B2", "BT-Tastatur", -70);
    paired.paired = true;
    let mut head = found("11:22:33:44:55:C3", "Kopfhoerer", -60);
    head.paired = true;
    head.connected = true;
    world.borrow_mut().bluetooth = Some(state(false, 4, 0));
    world.borrow_mut().bt_devices = Some(vec![paired, head]);
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "bluetooth",
    );
    let text = shown(&app);
    assert!(
        text.contains("BT-Tastatur") && text.contains("Kopfhoerer"),
        "{text}"
    );
    // paired and connected first: the headphones, then the keyboard
    let n = app.view.node(Act::BtPair(0)).expect("row");
    click(&mut app, n);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.disconnect 11:22:33:44:55:C3")
    );
    let n = app.view.node(Act::BtPair(1)).expect("row");
    click(&mut app, n);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.connect 11:22:33:44:55:B2")
    );
    let n = app.view.node(Act::BtForget(1)).expect("remove");
    click(&mut app, n);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.forget 11:22:33:44:55:B2")
    );

    // a search whose stack keeps the revision: the found device still appears
    world.borrow_mut().bluetooth = Some(state(true, 4, 1));
    app.poll().unwrap();
    world.borrow_mut().bt_devices.as_mut().unwrap().push(found(
        "C0:BB:AA:00:00:01/r",
        "BT-Maus",
        -40,
    ));
    app.poll().unwrap();
    assert!(shown(&app).contains("BT-Maus"), "found while searching");
}

/// 11.12a: Bluetooth on and off on its page, with the switch of the Wi-Fi page. Off hides the
/// devices (as Wi-Fi hides its networks); the switch shows what the service holds, also when
/// the page opens anew; a hardware switch that keeps the radio off leaves only its reason.
#[test]
fn the_radio_switch_turns_bluetooth_off_and_on_and_a_new_page_shows_it() {
    let world = board_world(1, true);
    let mut paired = found("11:22:33:44:55:B2", "BT-Tastatur", -70);
    paired.paired = true;
    world.borrow_mut().bluetooth = Some(state(false, 1, 0));
    world.borrow_mut().bt_devices = Some(vec![paired]);
    let size = content_size(1440.0, 900.0);
    let mut page = app(&world, Lang::En, ThemeKind::Dark, size, "bluetooth");
    let switch = page.view.node(Act::BtRadio).expect("the radio switch");
    assert_eq!(page.ui.is_on(switch).ok(), Some(true));
    assert!(shown(&page).contains("app.settings.bt.on"));
    assert!(page.view.node(Act::BtPair(0)).is_some(), "the devices");
    click(&mut page, switch);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.set false")
    );
    let text = shown(&page);
    assert!(text.contains("app.settings.bt.off"), "{text}");
    assert!(
        !text.contains("app.settings.status.bt.on"),
        "the switch says it"
    );
    for gone in [Act::BtScan, Act::BtPair(0), Act::BtForget(0)] {
        assert!(page.view.node(gone).is_none(), "{gone:?} while off");
    }

    // the page opened anew shows the service's state, and the switch turns it on again
    let mut again = app(&world, Lang::Ar, ThemeKind::Dark, size, "bluetooth");
    let switch = again.view.node(Act::BtRadio).expect("the radio switch");
    assert_eq!(again.ui.is_on(switch).ok(), Some(false));
    assert!(shown(&again).contains("app.settings.bt.off"));
    click(&mut again, switch);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("bluetooth.set true")
    );
    assert!(again.view.node(Act::BtScan).is_some(), "the search is back");

    // a switch on the device keeps the radio off: only the reason, no dead switch
    world.borrow_mut().bluetooth = Some(BluetoothState {
        on: false,
        switch_off: true,
        ..state(false, 2, 0)
    });
    let blocked = app(&world, Lang::De, ThemeKind::Light, size, "bluetooth");
    assert!(shown(&blocked).contains("app.settings.bt.blocked"));
    assert!(blocked.view.node(Act::BtRadio).is_none());
}
