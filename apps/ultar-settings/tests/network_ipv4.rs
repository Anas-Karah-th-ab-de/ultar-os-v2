//! Settings › Network (plan UI-UMBAU N4, R6): a fixed IPv4 address checked field by field and
//! sent on trial (`net.try_ipv4`), kept with "Keep" or taken back by the service after 15 s
//! (the page says so), back to DHCP the same way, and airplane mode.

mod common;

use common::*;
use ultar_bus::messages::net::{AddressMethod, Ipv4Trial, LinkState, NetLink, NetState};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::connect::FakeConnect;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn wired() -> Shared {
    let world = board_world(1, false);
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            airplane_possible: true,
            ethernet: vec![NetLink {
                name: "eth0".into(),
                state: LinkState::Connected,
                address: Some("10.0.2.15/24".into()),
                gateway: Some("10.0.2.2".into()),
                dns: vec!["10.0.2.3".into()],
                ..NetLink::default()
            }],
            ..NetState::default()
        });
        w.system.connect.trial = Some(Ipv4Trial::default());
    }
    world
}

fn open(world: &Shared) -> App {
    app(
        world,
        Lang::En,
        ThemeKind::Dark,
        content_size(1024.0, 768.0),
        "network",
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

fn tr(key: &str) -> String {
    translator(Lang::En).t(key).into_owned()
}

fn error_at(app: &App, field: usize) -> Option<String> {
    let f = app.view.dialog_fields[field];
    app.ui
        .error(f)
        .map(|l| l.resolve(app.ui.translator()).into_owned())
}

/// Replaces the text of dialog field `field`.
fn retype(app: &mut App, field: usize, text: &str) {
    let f = app.view.dialog_fields[field];
    app.ui.set_text(f, "").expect("clear");
    click(app, f);
    type_text(app, text);
}

fn method(world: &Shared) -> AddressMethod {
    world.borrow().net.as_ref().unwrap().ethernet[0].method
}

/// R6: the form starts with what the interface has; wrong fields say why at the field and
/// nothing is sent; a good form goes out on trial and the page asks to keep it.
#[test]
fn a_fixed_address_is_checked_at_its_fields_and_kept() {
    let world = wired();
    let mut app = open(&world);
    press(&mut app, Act::NetIpv4(0));
    assert_eq!(
        app.state.dialog.as_ref().map(|d| d.purpose),
        Some(DialogPurpose::NetIpv4(0))
    );
    let prefilled = app
        .ui
        .text(app.view.dialog_fields[0])
        .ok()
        .map(str::to_owned);
    assert_eq!(prefilled.as_deref(), Some("10.0.2.15"));
    retype(&mut app, 0, "10.0.2.300");
    retype(&mut app, 2, "192.168.1.1");
    let calls = log(&world).len();
    press(&mut app, Act::DialogOk);
    assert_eq!(log(&world).len(), calls, "nothing sent");
    assert_eq!(
        error_at(&app, 0),
        Some(tr("app.settings.net.ipv4.malformed"))
    );
    assert_eq!(error_at(&app, 3), None, "the name server is fine");
    retype(&mut app, 0, "10.0.2.50");
    press(&mut app, Act::DialogOk);
    assert_eq!(
        error_at(&app, 2),
        Some(tr("app.settings.net.ipv4.other_network"))
    );
    retype(&mut app, 2, "10.0.2.2");
    press(&mut app, Act::DialogOk);
    assert_eq!(
        last(&world),
        "net.try_ipv4 eth0 static 10.0.2.50/24 10.0.2.2 10.0.2.3"
    );
    assert_eq!(app.state.dialog, None);
    assert_eq!(method(&world), AddressMethod::Static);
    // the page asks to keep it
    assert!(app.view.node(Act::NetKeep).is_some(), "keep is offered");
    press(&mut app, Act::NetKeep);
    assert_eq!(last(&world), "net.keep_ipv4 eth0");
    assert!(app.view.node(Act::NetKeep).is_none(), "nothing waits");
    assert_eq!(method(&world), AddressMethod::Static, "kept");
    // back to DHCP: on trial as well, taken back at once with "Go back now"
    press(&mut app, Act::NetDhcp(0));
    assert_eq!(last(&world), "net.try_ipv4 eth0 dhcp");
    press(&mut app, Act::NetRevert);
    assert_eq!(last(&world), "net.revert_ipv4 eth0");
}

/// R6: without "Keep" the service takes the address back after 15 s; the page says so and
/// shows the previous setting.
#[test]
fn an_address_not_kept_comes_back_and_the_page_says_so() {
    let world = wired();
    let mut app = open(&world);
    press(&mut app, Act::NetIpv4(0));
    retype(&mut app, 0, "10.0.2.60");
    press(&mut app, Act::DialogOk);
    assert!(app.view.node(Act::NetKeep).is_some());
    let toasts = app.toasts_shown();
    // the service's 15 s are over
    FakeConnect(world.clone()).end_trial("eth0");
    app.poll().expect("poll");
    assert_eq!(
        app.toasts_shown(),
        toasts + 1,
        "the page says it was taken back"
    );
    assert!(app.view.node(Act::NetKeep).is_none());
    assert_eq!(method(&world), AddressMethod::Dhcp);
    assert!(app.view.node(Act::NetRenew(0)).is_some(), "DHCP again");
}

#[test]
fn airplane_mode_is_a_switch_when_the_device_has_radios() {
    let world = wired();
    let mut app = open(&world);
    press(&mut app, Act::NetAirplane);
    assert_eq!(last(&world), "net.set_airplane true");
    assert!(world.borrow().net.as_ref().unwrap().airplane);
    world.borrow_mut().net.as_mut().unwrap().airplane_possible = false;
    let app = open(&world);
    assert!(app.view.node(Act::NetAirplane).is_none(), "no dead switch");
}

#[test]
fn zz_diagnose() {
    use ultar_ui::event::{Event, Modifiers};
    let world = wired();
    let mut app = open(&world);
    let n = node(&app, Act::NetIpv4(0));
    app.ui.focus(n).expect("focus");
    let r = app.handle(Event::Key { key: Key::Space, modifiers: Modifiers::NONE });
    eprintln!("step1 {:?} dialog={:?}", r.as_ref().err(), app.state.dialog);
    eprintln!("fields {:?} content {:?}", app.view.dialog_fields, app.view.content);
    let f = app.view.dialog_fields[0];
    app.ui.set_text(f, "").expect("clear");
    let pos = center(&mut app, f);
    eprintln!("pos {pos:?}");
    for (i, e) in [
        Event::PointerMove { pos },
        Event::PointerDown { pos, button: ultar_ui::event::PointerButton::Primary },
        Event::PointerUp { pos, button: ultar_ui::event::PointerButton::Primary },
    ]
    .into_iter()
    .enumerate()
    {
        let r = app.handle(e);
        eprintln!("click {i} {:?} focused {:?}", r.as_ref().err(), app.ui.focused());
    }
    for c in "10.0".chars() {
        let r = app.handle(Event::Key { key: Key::Char(c), modifiers: Modifiers::NONE });
        eprintln!("char {c} {:?} acts {:?}", r.as_ref().err(), r.as_ref().map(|r| r.actions.clone()).ok());
    }
    let ok = node(&app, Act::DialogOk);
    app.ui.focus(ok).expect("focus");
    let r = app.handle(Event::Key { key: Key::Space, modifiers: Modifiers::NONE });
    eprintln!("ok {:?}", r.as_ref().err());
    panic!("diag");
}
