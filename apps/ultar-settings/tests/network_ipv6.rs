//! IPv6 on Settings › Network (OFFEN-PLAN 3.18): the switch, the addresses with where they are
//! from, a fixed address.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::net::{
    AddressMethod, Internet, Ipv6Address, Ipv6Link, Ipv6Origin, Ipv6State, LinkState, NetLink,
    NetState, Wired,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;

fn ipv6(on: bool) -> Ipv6State {
    let address = |a: &str, origin, duplicate| Ipv6Address {
        address: a.into(),
        origin,
        duplicate,
    };
    let link = Ipv6Link {
        interface: "eth0".into(),
        fixed: false,
        addresses: vec![
            address("2001:db8:1::7a/64", Ipv6Origin::Auto, false),
            address("fe80::1c2/64", Ipv6Origin::LinkLocal, false),
        ],
        gateway: Some("fe80::1".into()),
        dns: vec!["2001:db8:1::53".into()],
    };
    Ipv6State {
        possible: true,
        on,
        links: if on { vec![link] } else { Vec::new() },
    }
}

fn world(state: Option<Ipv6State>) -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            wired: Some(Wired {
                speed_mbit: Some(1_000),
            }),
            ethernet: vec![NetLink {
                name: "eth0".into(),
                state: LinkState::Connected,
                method: AddressMethod::Dhcp,
                address: Some("192.168.1.20/24".into()),
                ..NetLink::default()
            }],
            internet: Internet::Connected,
            ..NetState::default()
        });
        w.system.connect.rules.ipv6 = state;
        let panels = w.panels.as_mut().unwrap();
        panels.push(groups_world::panel(
            "network",
            vec![groups_world::flag("network.ipv6")],
        ));
    }
    world
}

#[test]
fn the_switch_is_on_the_page_and_the_addresses_say_where_they_are_from() {
    for lang in LANGS {
        let off = world(Some(ipv6(false)));
        let mut app = tall(&off, lang, "network", 1300.0);
        assert!(app.view.node(Act::PanelItem(0)).is_some(), "{lang:?}");
        assert!(!said(&mut app).contains("fe80"));
        toggle(&mut app, Act::PanelItem(0), true);
        assert_eq!(last(&off), "settings.set network.ipv6=Flag(true)");

        // the network service switched it on: the page shows it by itself
        off.borrow_mut().system.connect.rules.ipv6 = Some(ipv6(true));
        app.poll().unwrap();
        let text = said(&mut app);
        for shown in [
            "2001:db8:1::7a/64",
            "fe80::1c2/64",
            "fe80::1",
            "2001:db8:1::53",
        ] {
            assert!(text.contains(shown), "{lang:?}: {shown}\n{text}");
        }
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-ipv6-{}", lang.code()));
    }
}

#[test]
fn a_fixed_address_is_checked_set_and_taken_back() {
    let world = world(Some(ipv6(true)));
    let mut app = tall(&world, Lang::En, "network", 1300.0);
    press(&mut app, Act::NetIpv6(0));
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::NetIpv6(0)));
    let calls = log(&world).len();
    type_field(&mut app, 0, "192.168.1.5/24");
    press(&mut app, Act::DialogOk);
    let wrong = Some("app.settings.net.ipv6.error.address".to_owned());
    assert_eq!(dialog_error(&app), wrong);
    type_field(&mut app, 0, "2001:db8:1::20/64");
    type_field(&mut app, 1, "gateway");
    press(&mut app, Act::DialogOk);
    let wrong = Some("app.settings.net.ipv6.error.router".to_owned());
    assert_eq!(dialog_error(&app), wrong);
    assert_eq!(log(&world).len(), calls, "nothing was sent");
    type_field(&mut app, 0, "2001:db8:1::20/64");
    type_field(&mut app, 1, "fe80::1");
    press(&mut app, Act::DialogOk);
    assert!(app.state.dialog.is_none());
    let sent = last(&world);
    assert!(sent.starts_with("net.set_ipv6 eth0 Static"), "{sent}");
    assert!(sent.contains("2001:db8:1::20/64") && sent.contains("fe80::1"));
    let text = said(&mut app);
    assert!(text.contains("2001:db8:1::20/64") && text.contains("Fixed"));
    press(&mut app, Act::NetIpv6Auto(0));
    assert_eq!(last(&world), "net.set_ipv6 eth0 Auto");
    assert!(app.view.node(Act::NetIpv6Auto(0)).is_none());
}

#[test]
fn a_kernel_without_ipv6_shows_nothing_of_it() {
    let none = Ipv6State {
        possible: false,
        ..Ipv6State::default()
    };
    for state in [Some(none), None] {
        let mut app = tall(&world(state), Lang::En, "network", 1100.0);
        assert!(app.view.node(Act::PanelItem(0)).is_none());
        assert!(!said(&mut app).contains("IPv6"));
    }
}
