//! Settings › Network beside the connection itself: the rules per network (OFFEN-PLAN 8.2b), an
//! app's networks and the question for a right (3.18), the VPN, sharing the internet (8.1). The
//! sign-in (802.1X) is in `sign_in.rs`.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::filepick::{Choice, Picked};
use ultar_bus::messages::launcher::AskRightReply;
use ultar_bus::messages::net::{
    AddressMethod, AppNetworks, AppRulesReply, Internet, LinkState, NetLink, NetState, NetworkId,
    NetworkRole, NetworkRule, NetworkTrust,
};
use ultar_bus::messages::vpn::{VpnProfile, VpnState, VpnStatus};
use ultar_i18n::Lang;
use ultar_settings::action::{Act, NetAct};
use ultar_settings::service::fake::Shared;
use ultar_settings::service::net::NetWorld;
use ultar_settings::service::system::AppEntry;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;

const fn net(act: NetAct) -> Act {
    Act::Net(act)
}

/// A device with a cable, the Wi-Fi network "Zuhause" and a saved one.
fn world() -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            wifi_present: true,
            wifi_on: true,
            ssid: Some("Zuhause".into()),
            networks_supported: true,
            ethernet: vec![NetLink {
                name: "enp3s0".into(),
                state: LinkState::Connected,
                method: AddressMethod::Dhcp,
                address: Some("192.168.1.20/24".into()),
                ..NetLink::default()
            }],
            internet: Internet::Connected,
            ..NetState::default()
        });
        w.system.connect.known = Some(vec!["Zuhause".into(), "Telefon".into()]);
        w.system.connect.rules.net = NetWorld {
            rules: Some(Vec::new()),
            apps: Some(AppRulesReply {
                rules: Vec::new(),
                enforced: true,
            }),
            ..NetWorld::default()
        };
        w.system.apps = Some(vec![AppEntry {
            id: "org.ultar.files".into(),
            version: "0.9.10".into(),
            permissions: vec![("network".into(), true), ("background".into(), false)],
            rest: None,
        }]);
    }
    world
}

fn rules(world: &Shared) -> Vec<NetworkRule> {
    let rules = &world.borrow().system.connect.rules;
    rules.net.rules.clone().expect("rules")
}

fn open(world: &Shared, lang: Lang, page: SubPage) -> App {
    let mut app = tall(world, lang, "network", 1300.0);
    press(&mut app, Act::OpenPage(page));
    assert_eq!(app.state.sub, page);
    app
}

#[test]
fn a_network_gets_its_rule_and_the_automatic_one_takes_it_away() {
    let world = world();
    let mut app = open(&world, Lang::De, SubPage::NetRules);
    let page = said(&mut app);
    assert!(page.contains("Kabel") && page.contains("enp3s0"), "{page}");

    // the second network: the Wi-Fi in use
    choose(&mut app, net(NetAct::RuleOf), 1);
    assert!(said(&mut app).contains("Zuhause"));
    choose(&mut app, net(NetAct::Role), 3);
    choose(&mut app, net(NetAct::Trust), 2);
    toggle(&mut app, net(NetAct::Metered), true);
    let wifi = NetworkId::Wifi("Zuhause".into());
    let mut wanted = NetworkRule {
        role: NetworkRole::Backup,
        trust: NetworkTrust::Public,
        metered: true,
        ..NetworkRule::automatic(wifi.clone())
    };
    assert_eq!(rules(&world), [wanted.clone()]);
    let page = said(&mut app);
    assert!(
        page.contains("Nur als Reserve") && page.contains("Fremden"),
        "{page}"
    );

    (wanted.metric, wanted.domains) = (Some(20), vec!["firma.example".into(), "intern".into()]);
    rank_and_names(&mut app);
    assert_eq!(rules(&world), [wanted]);
    assert!(said(&mut app).contains("firma.example · intern"));

    // everything automatic again: no entry, and the same network is still shown
    press(&mut app, net(NetAct::More));
    let filled: Vec<&str> = (app.view.dialog_fields.iter())
        .map(|f| app.ui.text(*f).unwrap())
        .collect();
    assert_eq!(filled, ["20", "firma.example, intern"]);
    type_field(&mut app, 0, "");
    type_field(&mut app, 1, "");
    press(&mut app, Act::DialogOk);
    choose(&mut app, net(NetAct::Role), 0);
    choose(&mut app, net(NetAct::Trust), 0);
    toggle(&mut app, net(NetAct::Metered), false);
    assert!(rules(&world).is_empty());
    assert_eq!(app.state.status.lines.more.chosen, Some(wifi));

    // the service refuses: said in a notice, the page shows what is
    world.borrow_mut().refuse = Some(ultar_bus::Text::key("settings.error.refused"));
    choose(&mut app, net(NetAct::Role), 1);
    assert_eq!(app.toasts_shown(), 1);
    assert!(rules(&world).is_empty());
}

/// Rank 20 and two names for the network shown; what is no rank or no name stays in the dialog.
fn rank_and_names(app: &mut App) {
    press(app, net(NetAct::More));
    type_field(app, 0, "0");
    press(app, Act::DialogOk);
    let rank = "app.settings.net.more.error.rank".to_owned();
    assert_eq!(dialog_error(app), Some(rank));
    type_field(app, 0, "20");
    type_field(app, 1, "firma example/");
    press(app, Act::DialogOk);
    let names = "app.settings.net.more.error.names".to_owned();
    assert_eq!(dialog_error(app), Some(names));
    type_field(app, 0, "20");
    type_field(app, 1, "*.firma.example, intern");
    press(app, Act::DialogOk);
    assert!(app.state.dialog.is_none());
}

#[test]
fn the_vpn_has_only_names_and_the_pages_are_translated_everywhere() {
    for lang in LANGS {
        let world = world();
        {
            let mut w = world.borrow_mut();
            let more = &mut w.system.connect.rules.net;
            more.vpn = Some(vpn(&["office"]));
            let of = |name: &str| NetworkRule::automatic(NetworkId::Wired(name.into()));
            more.rules = Some(vec![NetworkRule {
                metric: Some(20),
                domains: vec!["firma.example".into()],
                role: NetworkRole::Internet,
                ..of("enp3s0")
            }]);
        }
        let mut app = tall(&world, lang, "network", 1500.0);
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-netz-{}", lang.code()));
        for (page, name) in [(SubPage::NetRules, "netzregeln"), (SubPage::NetVpn, "vpn")] {
            let mut app = open(&world, lang, page);
            assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
            shot(&mut app, &format!("ober-{name}-{}", lang.code()));
            let mut app = phone(&world, lang, "network", 1500.0);
            press(&mut app, Act::OpenPage(page));
            shot(&mut app, &format!("ober-{name}-schmal-{}", lang.code()));
        }
        let mut app = open(&world, lang, SubPage::NetRules);
        let last = 3;
        choose(&mut app, net(NetAct::RuleOf), last);
        assert!(
            app.view.node(net(NetAct::Role)).is_none(),
            "the VPN goes over the others"
        );
        press(&mut app, net(NetAct::More));
        assert_eq!(app.view.dialog_fields.len(), 1);
        shot(&mut app, &format!("ober-netznamen-{}", lang.code()));
        type_field(&mut app, 0, "firma.example");
        press(&mut app, Act::DialogOk);
        let rule = rules(&world)
            .into_iter()
            .find(|r| r.network == NetworkId::Vpn);
        assert_eq!(rule.expect("a rule").domains, ["firma.example"]);
    }
}

#[test]
fn without_rules_in_the_service_the_page_offers_none() {
    let world = world();
    world.borrow_mut().system.connect.rules.net = NetWorld::default();
    let app = tall(&world, Lang::En, "network", 1300.0);
    for page in [SubPage::NetRules, SubPage::NetVpn] {
        assert!(app.view.node(Act::OpenPage(page)).is_none(), "{page:?}");
    }
    let app = tall(&world, Lang::En, "apps", 1300.0);
    assert!(app.view.node(net(NetAct::AppNetworks(0))).is_none());
}

<<<<<<< HEAD
/// Board *SettingsNetworkMore*: the line says how things stand, and all of it on a phone too;
=======
/// Draft board *SettingsNetworkMore*: the line says how things stand, and all of it on a phone too;
>>>>>>> fb91c4e16
/// what the arrow opens is the arrow's name.
#[test]
fn the_way_to_a_page_says_how_things_stand() {
    for lang in LANGS {
        let world = world();
        world.borrow_mut().system.connect.rules.net.vpn = Some(vpn(&[]));
        let ways = [
            (SubPage::NetRules, "app.settings.net.rules.none"),
            (SubPage::NetVpn, "app.settings.net.vpn.none"),
        ];
        for mut app in [
            tall(&world, lang, "network", 1500.0),
            phone(&world, lang, "network", 2600.0),
        ] {
            for (page, state) in ways {
                let state = word(&app, state);
                let said = places(&mut app, &state);
                let arrow = place_of(&mut app, Act::OpenPage(page));
                let line = said.iter().find(|at| in_line(**at, arrow));
                assert!(line.is_some(), "{lang:?}: {state} {said:?}, {arrow:?}");
            }
        }
    }
    // too long for a phone in one line: it goes on in a second one
    let mut app = phone(&world(), Lang::De, "network", 2600.0);
    let none = word(&app, "app.settings.net.rules.none");
    assert!(places(&mut app, &none)[0].h > 30.0);
}

<<<<<<< HEAD
/// Board *SettingsAppNetworks*: a card for each app, in it a line for each permission; the line
=======
/// Draft board *SettingsAppNetworks*: a card for each app, in it a line for each permission; the line
>>>>>>> fb91c4e16
/// of the network has the choice and the switch.
#[test]
fn every_app_has_a_card_with_a_line_for_each_permission() {
    let world = world();
    let entry = |id: &str, permissions: &[(&str, bool)]| AppEntry {
        id: id.into(),
        version: "0.9.10".into(),
        permissions: permissions.iter().map(|p| (p.0.into(), p.1)).collect(),
        rest: None,
    };
    world.borrow_mut().system.apps = Some(vec![
        entry("browser", &[("network", true), ("background", false)]),
        entry("pdf", &[]),
        entry("media", &[("network", true)]),
    ]);
    for lang in LANGS {
        let mut app = tall(&world, lang, "apps", 1300.0);
        let named = |app: &mut App, key: &str| {
            let words = word(app, key);
            places(app, &words)
        };
        let [browser, pdf, media] = ["browser", "pdf", "media"].map(|id| {
            let at = named(&mut app, &format!("app.settings.app.{id}"));
            assert_eq!(at.len(), 1, "{lang:?}: {id} is named once");
            at[0]
        });
        let lines = named(&mut app, "app.settings.permission.network");
        assert_eq!(
            lines.len(),
            2,
            "{lang:?}: the line is named after what it is about"
        );
        let nothing = named(&mut app, "app.settings.apps.no_permissions")[0];
        let order = [browser, lines[0], pdf, nothing, media, lines[1]];
        assert!(
            order.windows(2).all(|w| w[0].y < w[1].y),
            "{lang:?}: {order:?}"
        );
        for (n, line) in [(0, lines[0]), (2, lines[1])] {
            for act in [net(NetAct::AppNetworks(n)), Act::AppRevoke(n, 0)] {
                assert!(in_line(place_of(&mut app, act), line), "{lang:?}: {act:?}");
            }
        }
        shot(&mut app, &format!("ober-apps-karten-{}", lang.code()));
<<<<<<< HEAD
        // a phone has room for the choice and the switch as well
        let mut app = phone(&world, lang, "apps", 1500.0);
        for act in [net(NetAct::AppNetworks(0)), Act::AppRevoke(0, 0)] {
            let at = place_of(&mut app, act);
            assert!(at.x >= 16.0 && at.right() <= 344.0, "{lang:?}: {act:?}");
        }
        shot(&mut app, &format!("ober-apps-karten-handy-{}", lang.code()));
=======
>>>>>>> fb91c4e16
    }
}

fn app_rule(world: &Shared) -> Option<AppNetworks> {
    let rules = &world.borrow().system.connect.rules.net;
    let own = rules.apps.as_ref().expect("rules").rules.first().cloned();
    own.map(|r| r.networks)
}

/// OFFEN-PLAN 3.18: "only the home network" and the other choices for one app.
#[test]
fn an_app_is_held_to_the_networks_chosen_for_it() {
    let world = world();
    let mut app = tall(&world, Lang::De, "apps", 1300.0);
    let select = net(NetAct::AppNetworks(0));
    choose(&mut app, select, 1);
    assert_eq!(app_rule(&world), Some(AppNetworks::Unmetered));
    choose(&mut app, select, 3);
    assert_eq!(app_rule(&world), Some(AppNetworks::Blocked));

    // only chosen ones: a dialog; nothing chosen is said, "Cancel" changes nothing
    choose(&mut app, select, 2);
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::AppNetworks(0)));
    shot(&mut app, "ober-app-netze-de");
    press(&mut app, Act::DialogOk);
    let empty = "app.settings.apps.networks.empty".to_owned();
    assert_eq!(dialog_error(&app), Some(empty));
    press(&mut app, Act::DialogCancel);
    assert_eq!(app_rule(&world), Some(AppNetworks::Blocked));

    choose(&mut app, select, 2);
    // the cable, the Wi-Fi in use, the saved one
    toggle(&mut app, net(NetAct::AppPick(0)), true);
    toggle(&mut app, net(NetAct::AppPick(1)), true);
    toggle(&mut app, net(NetAct::AppPick(0)), false);
    press(&mut app, Act::DialogOk);
    let home = NetworkId::Wifi("Zuhause".into());
    assert_eq!(app_rule(&world), Some(AppNetworks::Only(vec![home])));
    assert!(
        said(&mut app).contains("Nur: WLAN „Zuhause“"),
        "{}",
        said(&mut app)
    );
    shot(&mut app, "ober-apps-netze-de");
    choose(&mut app, select, 0);
    assert_eq!(app_rule(&world), None, "every network is no entry");
}

/// A permission that was taken back (or never given) can be switched on: the launcher asks the
/// person in the system dialog. Until 25.12.2026 the switch was dead, and the phone app without its
/// window header could not be brought back.
#[test]
fn a_permission_is_switched_on_by_the_persons_answer_in_the_system_dialog() {
    let world = world();
    let mut app = tall(&world, Lang::De, "apps", 1300.0);
    let background = Act::AppRevoke(0, 1);
    let switch = node(&app, background);
    assert!(!app.ui.is_disabled(switch));
    toggle(&mut app, background, true);
    let asked = "launcher.ask_right org.ultar.files background";
    assert_eq!(last(&world), asked);
    // the question is open: the switches wait, nothing is given
    let switch = node(&app, background);
    assert!(app.ui.is_disabled(switch));
    app.poll().unwrap();
    assert!(!app.state.more.apps[0].permissions[1].1);

    let answer = |granted, next_start| {
        world.borrow_mut().system.connect.rules.answer = Some(AskRightReply {
            granted,
            next_start,
        });
    };
    answer(false, false);
    app.poll().unwrap();
    let switch = node(&app, background);
    assert!(!app.ui.is_disabled(switch) && !app.state.more.apps[0].permissions[1].1);
    assert_eq!(app.toasts_shown(), 0, "the person knows what they said");

    // allowed: on, and the page says when it holds
    answer(true, true);
    toggle(&mut app, background, true);
    assert!(app.state.more.apps[0].permissions[1].1);
    assert_eq!(app.toasts_shown(), 1);
    toggle(&mut app, background, false);
    assert_eq!(last(&world), "launcher.revoke org.ultar.files background");
}

fn vpn(names: &[&str]) -> VpnState {
    let profile = |name: &&str| VpnProfile {
        name: (*name).into(),
        endpoint: "vpn.firma.example:51820".into(),
        addresses: vec!["10.8.0.2/32".into()],
        full_tunnel: true,
    };
    VpnState {
        available: true,
        profiles: names.iter().map(profile).collect(),
        active: names.first().map(|n| (*n).into()),
        status: if names.is_empty() {
            VpnStatus::Off
        } else {
            VpnStatus::Up
        },
        ..VpnState::default()
    }
}

/// Files answers the last question with `name` holding `bytes`.
fn chosen(world: &Shared, name: &str, bytes: &[u8]) {
    let uri = format!("files://downloads/{name}");
    let mut w = world.borrow_mut();
    let picker = &mut w.system.picker;
    let ticket = picker.asked.last().expect("a question").1.clone();
    picker.files.push((uri.clone(), bytes.to_vec()));
    picker.answers = vec![Picked {
        ticket,
        choice: Some(Choice {
            path: format!("/areas/downloads/{name}"),
            uri,
            name: name.into(),
        }),
        replace: false,
    }];
}

#[test]
fn a_tunnel_comes_from_its_file_and_goes_after_a_question() {
    let world = world();
    world.borrow_mut().system.connect.rules.net.vpn = Some(vpn(&[]));
    let mut app = open(&world, Lang::En, SubPage::NetVpn);
    assert!(said(&mut app).contains("No tunnel saved"));
    let names = |world: &Shared| -> Vec<String> {
        let vpn = world.borrow().system.connect.rules.net.vpn.clone();
        vpn.unwrap().profiles.into_iter().map(|p| p.name).collect()
    };
    let conf = b"[Interface]\nPrivateKey = x\n[Peer]\n";
    for _ in 0..2 {
        press(&mut app, net(NetAct::VpnImport));
        chosen(&world, "Office.conf", conf);
        app.poll().unwrap();
    }
    assert_eq!(
        names(&world),
        ["office", "office-2"],
        "the same name once more"
    );
    press(&mut app, net(NetAct::VpnImport));
    chosen(&world, "holiday.conf", b"\xff\xd8 a picture");
    app.poll().unwrap();
    assert_eq!(names(&world).len(), 2, "no tunnel in it");
    assert_eq!(app.toasts_shown(), 3);
    let calls = log(&world).join("\n");
    assert!(!calls.contains("PrivateKey"), "{calls}");

    toggle(&mut app, net(NetAct::VpnSwitch(1)), true);
    assert_eq!(last(&world), "vpn.set office-2 true");
    assert!(said(&mut app).contains("is connecting"));
    // the service says it stands: the page follows by itself
    let connected = |v: &mut Option<VpnState>| v.as_mut().unwrap().status = VpnStatus::Up;
    connected(&mut world.borrow_mut().system.connect.rules.net.vpn);
    app.poll().unwrap();
    assert!(said(&mut app).contains("Connected through"));
    assert!(!said(&mut app).contains("cut off"));
    // it could not start: nothing goes around it, so the page says why there is no internet and how to go on
    let failed = |v: &mut Option<VpnState>| v.as_mut().unwrap().status = VpnStatus::Failed;
    failed(&mut world.borrow_mut().system.connect.rules.net.vpn);
    app.poll().unwrap();
    let page = said(&mut app);
    assert!(page.contains("could not start") && page.contains("cut off from the internet"));
    toggle(&mut app, net(NetAct::VpnSwitch(1)), false);
    assert_eq!(last(&world), "vpn.set office-2 false");
    assert!(!said(&mut app).contains("cut off"));

    press(&mut app, net(NetAct::VpnRemove(1)));
    press(&mut app, Act::DialogCancel);
    assert_eq!(names(&world).len(), 2);
    press(&mut app, net(NetAct::VpnRemove(1)));
    press(&mut app, Act::DialogOk);
    assert_eq!(names(&world), ["office"]);
}

/// The question names a tunnel; another program takes the one above it away before the person
/// answers. "Remove" means the tunnel that was asked about.
#[test]
fn a_question_keeps_to_its_tunnel_while_the_list_changes() {
    let world = world();
    let saved = |names: &[&str]| {
        world.borrow_mut().system.connect.rules.net.vpn = Some(vpn(names));
    };
    saved(&["home", "office", "travel"]);
    let mut app = open(&world, Lang::En, SubPage::NetVpn);
    press(&mut app, net(NetAct::VpnRemove(1)));
    saved(&["office", "travel"]);
    app.poll().unwrap();
    press(&mut app, Act::DialogOk);
    assert_eq!(last(&world), "vpn.remove office");
    assert!(!said(&mut app).contains("home"), "and then the new list");
}
