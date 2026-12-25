//! Sharing the internet on Settings › Network (OFFEN-PLAN 8.1): the switch and what it says, the
//! port, the network of the person for the guests, a Wi-Fi with name and password, who is there.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{
    AddressMethod, Hotspot, HotspotCard, HotspotGuest, HotspotPhase, HotspotProblem, Internet,
    LinkState, NetLink, NetState, Wired,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_settings::view::net_share::state_key;

fn card(interface: &str, wireless: bool) -> HotspotCard {
    HotspotCard {
        interface: interface.into(),
        wireless,
    }
}

fn guest(name: Option<&str>, last: u8) -> HotspotGuest {
    HotspotGuest {
        name: name.map(str::to_owned),
        address: format!("10.42.0.{last}"),
        mac: format!("02:00:00:00:02:{last:02x}"),
    }
}

/// A device with its internet at `eth0` and a second cable.
fn world(hotspot: Option<Hotspot>) -> Shared {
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
        w.system.connect.rules.hotspot = hotspot;
        w.system.connect.rules.hotspot_password = Some(Secret::new("k7mp-9xza-qwer".into()));
    }
    world
}

fn off() -> Hotspot {
    Hotspot {
        internet: true,
        cards: vec![card("eth1", false)],
        ..Hotspot::default()
    }
}

fn change(world: &Shared, f: impl FnOnce(&mut Hotspot)) {
    f(world
        .borrow_mut()
        .system
        .connect
        .rules
        .hotspot
        .as_mut()
        .unwrap());
}

#[test]
fn a_cable_is_shared_and_the_page_says_who_is_there() {
    for lang in LANGS {
        let world = world(Some(off()));
        let mut app = tall(&world, lang, "network", 1500.0);
        assert!(
            app.view.node(Act::NetShareWifi).is_none(),
            "a cable has no name"
        );
        toggle(&mut app, Act::NetShare, true);
        // the first port until the person has chosen one
        assert_eq!(
            last(&world),
            "net.set_hotspot true eth1 \"\" Auto lan=false start=false"
        );
        toggle(&mut app, Act::NetShareLan, true);
        assert_eq!(
            last(&world),
            "net.set_hotspot true eth1 \"\" Auto lan=true start=false"
        );
        change(&world, |h| {
            h.phase = HotspotPhase::On;
            h.guests = vec![guest(Some("Laptop"), 17), guest(None, 18)];
        });
        app.poll().unwrap();
        let text = said(&mut app);
        for shown in ["Laptop", "10.42.0.17", "02:00:00:00:02:12", "10.42.0.18"] {
            assert!(text.contains(shown), "{lang:?}: {shown}\n{text}");
        }
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("netz-teilen-{}", lang.code()));
        toggle(&mut app, Act::NetShare, false);
        assert_eq!(
            last(&world),
            "net.set_hotspot false eth1 \"\" Auto lan=true start=false"
        );
    }
}

#[test]
fn what_is_in_the_way_has_its_own_words() {
    use HotspotProblem as P;
    let all = [
        P::NoCard,
        P::InUse,
        P::OtherRouter,
        P::NoCable,
        P::RadioOff,
        P::NoAccessPoint,
        P::Refused,
    ];
    let waits = |p| Hotspot {
        phase: HotspotPhase::Waiting,
        problem: Some(p),
        ..off()
    };
    let mut keys: Vec<_> = all.map(|p| state_key(&waits(p))).to_vec();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), all.len());
    for lang in LANGS {
        let world = world(Some(waits(P::OtherRouter)));
        let mut app = tall(&world, lang, "network", 1500.0);
        for p in all {
            change(&world, |h| h.problem = Some(p));
            app.poll().unwrap();
            assert_eq!(
                untranslated(&mut app),
                Vec::<String>::new(),
                "{lang:?} {p:?}"
            );
        }
    }
}

#[test]
fn a_wifi_for_guests_has_a_name_a_password_and_a_band() {
    let state = Hotspot {
        cards: vec![card("eth1", false), card("wlan0", true)],
        ..off()
    };
    for lang in LANGS {
        let world = world(Some(state.clone()));
        let mut app = tall(&world, lang, "network", 1700.0);
        choose(&mut app, Act::NetSharePort, 1);
        assert_eq!(
            last(&world),
            "net.set_hotspot false wlan0 \"\" Auto lan=false start=false"
        );
        assert!(
            !said(&mut app).contains("k7mp"),
            "nobody asked for the password"
        );
        press(&mut app, Act::NetSharePassword);
        assert_eq!(last(&world), "net.hotspot_password");
        assert!(said(&mut app).contains("k7mp-9xza-qwer"));
        change(&world, |h| {
            (h.phase, h.network) = (HotspotPhase::On, Some("Ultar ABCD".into()));
        });
        app.poll().unwrap();
        assert!(said(&mut app).contains("Ultar ABCD"));
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("netz-teilen-wlan-{}", lang.code()));
        press(&mut app, Act::NetSharePassword);
        assert!(!said(&mut app).contains("k7mp"), "hidden again");
        choose(&mut app, Act::NetShareBand, 2);
        assert!(last(&world).contains("Ghz5"));
    }
}

#[test]
fn name_and_password_are_checked_before_they_are_sent() {
    let state = Hotspot {
        cards: vec![card("wlan0", true)],
        ..off()
    };
    let world = world(Some(state));
    let mut app = tall(&world, Lang::En, "network", 1500.0);
    press(&mut app, Act::NetShareWifi);
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::NetShare));
    let calls = log(&world).len();
    type_field(&mut app, 0, "Bei Anna");
    type_field(&mut app, 1, "kurz");
    press(&mut app, Act::DialogOk);
    assert_eq!(
        dialog_error(&app),
        Some("app.settings.net.share.wifi.error".to_owned())
    );
    assert_eq!(log(&world).len(), calls, "nothing was sent");
    type_field(&mut app, 0, "Bei Anna");
    type_field(&mut app, 1, "lang genug");
    press(&mut app, Act::DialogOk);
    assert!(app.state.dialog.is_none());
    let sent = last(&world);
    assert!(
        sent.contains("\"Bei Anna\"") && sent.ends_with("new password"),
        "{sent}"
    );
    let kept = world.borrow().system.connect.rules.hotspot_password.clone();
    assert_eq!(kept.as_ref().map(Secret::expose), Some("lang genug"));
}

#[test]
fn one_port_alone_is_a_sentence_and_a_service_that_cannot_is_nothing() {
    let alone = Hotspot {
        cards: Vec::new(),
        ..off()
    };
    let mut app = tall(&world(Some(alone)), Lang::En, "network", 1300.0);
    assert!(app.view.node(Act::NetShare).is_none());
    assert!(said(&mut app).contains("second network port"));
    let mut app = tall(&world(None), Lang::En, "network", 1300.0);
    assert!(!said(&mut app).contains("Share the internet"));
}
