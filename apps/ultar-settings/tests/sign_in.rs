//! The sign-in at a network that asks for a name (802.1X, OFFEN-PLAN 8.5; board SettingsSignIn): a
//! company's Wi-Fi from the list of networks, and a cable from the rules of the network.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::filepick::{Choice, Picked};
use ultar_bus::messages::net::{
    AddressMethod, JoinOutcome, JoinSignInReply, LinkState, NetLink, NetState, NetworkInfo, SignIn,
    SignInMethod, SignInPhase, SignInProblem, WifiSecurity, WiredSignIn,
};
use ultar_i18n::Lang;
use ultar_settings::action::{Act, NetAct};
use ultar_settings::service::fake::Shared;
use ultar_settings::service::net::NetWorld;
use ultar_settings::state::net::{KeyFile, SignInField};
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;

const PEM: &[u8] = b"-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";

const fn net(act: NetAct) -> Act {
    Act::Net(act)
}

fn world() -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.net = Some(NetState {
            wifi_present: true,
            wifi_on: true,
            networks_supported: true,
            ethernet: vec![NetLink {
                name: "enp3s0".into(),
                state: LinkState::Connected,
                method: AddressMethod::Dhcp,
                ..NetLink::default()
            }],
            wifi_link: Some(NetLink::default()),
            ..NetState::default()
        });
        w.system.connect.networks = Some(vec![NetworkInfo {
            ssid: "eduroam".into(),
            bssid: "aa:bb:cc:dd:ee:01".into(),
            signal_percent: 80,
            frequency_mhz: 5180,
            security: WifiSecurity::Enterprise,
            known: false,
            joinable: true,
            connected: false,
        }]);
        w.system.connect.known = Some(Vec::new());
        w.system.connect.rules.net = NetWorld {
            rules: Some(Vec::new()),
            cable: Some(WiredSignIn::default()),
            ..NetWorld::default()
        };
    }
    world
}

/// Files answers the open question with the file `name`.
fn chosen(world: &Shared, app: &mut App, file: KeyFile, (name, bytes): (&str, &[u8])) {
    press(app, net(NetAct::SignInFile(file)));
    let uri = format!("files://downloads/{name}");
    {
        let mut w = world.borrow_mut();
        let picker = &mut w.system.picker;
        let ticket = picker.asked.last().expect("a question").1.clone();
        picker.files.retain(|(u, _)| *u != uri);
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
    app.poll().unwrap();
}

/// Which field the dialog finds fault with, and the text of it.
fn wrong(app: &App) -> Option<(Option<SignInField>, String)> {
    let wrong = app.state.status.lines.more.sign_in.wrong.clone();
    wrong.map(|(field, text)| (field, text.key))
}

fn sent(world: &Shared) -> Vec<(Option<String>, SignIn, bool)> {
    world.borrow().system.connect.rules.net.sign_ins.clone()
}

/// The next sign-in is answered later, with the server's no.
fn refuses(world: &Shared) {
    let mut w = world.borrow_mut();
    let more = &mut w.system.connect.rules.net;
    more.sign_in_slow = true;
    more.sign_in_answer = Some(JoinSignInReply {
        outcome: JoinOutcome::WrongPassword,
        problem: Some(SignInProblem::Refused),
    });
}

/// What a refused dialog says: the field, and why.
fn at(field: SignInField, key: &str) -> Option<(Option<SignInField>, String)> {
    Some((Some(field), format!("app.settings.{key}")))
}

/// What is missing is said at its field, one after the other, and what was typed stays.
fn fills_what_is_missing(app: &mut App) {
    press(app, Act::DialogOk);
    let name = at(SignInField::Identity, "signin.missing.identity");
    assert_eq!(wrong(app), name);
    type_field(app, 0, "anna@uni.example");
    press(app, Act::DialogOk);
    assert_eq!(wrong(app), at(SignInField::Password, "wifi.join.empty"));
    type_field(app, 1, "geheim-genug");
    press(app, Act::DialogOk);
    let server = at(SignInField::Domain, "signin.missing.server");
    assert_eq!(wrong(app), server);
}

#[test]
fn a_companys_wifi_is_joined_with_name_and_password_and_a_known_server() {
    let world = world();
    let mut app = tall(&world, Lang::De, "wifi", 1300.0);
    press(&mut app, Act::WifiJoin(0));
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::SignIn), "not a password alone");
    assert!(said(&mut app).contains("eduroam"));
    shot(&mut app, "ober-anmeldung-de");

    fills_what_is_missing(&mut app);
    assert!(sent(&world).is_empty(), "never without a server to check");

    // the operator's certificate says who the server is; a file that is none is refused by name
    chosen(
        &world,
        &mut app,
        KeyFile::Authority,
        ("notes.txt", b"no certificate"),
    );
    let none = "app.settings.signin.file.no_certificate".to_owned();
    assert_eq!(wrong(&app), Some((None, none)));
    chosen(&world, &mut app, KeyFile::Authority, ("uni-ca.pem", PEM));
    assert_eq!(wrong(&app), None);
    assert!(said(&mut app).contains("uni-ca.pem"));
    let typed = [0, 1].map(|n: usize| app.ui.text(app.view.dialog_fields[n]).unwrap());
    assert_eq!(typed, ["anna@uni.example", "geheim-genug"]);

    // refused by the server: the dialog stays, the answer is waited for without holding the window
    refuses(&world);
    press(&mut app, Act::DialogOk);
    assert!(app.state.status.lines.more.sign_in.busy);
    press(&mut app, Act::DialogOk);
    assert_eq!(sent(&world).len(), 1, "one at a time");
    world.borrow_mut().system.connect.rules.net.sign_in_slow = false;
    app.poll().unwrap();
    let refused = at(SignInField::Password, "signin.problem.refused");
    assert_eq!(wrong(&app), refused);

    world.borrow_mut().system.connect.rules.net.sign_in_answer = None;
    press(&mut app, Act::DialogOk);
    assert!(app.state.dialog.is_none(), "connected");
    let (ssid, sign_in, remember) = sent(&world).pop().unwrap();
    assert_eq!((ssid.as_deref(), remember), (Some("eduroam"), true));
    assert_eq!(sign_in.identity, "anna@uni.example");
    assert_eq!(sign_in.password.unwrap().expose(), "geheim-genug");
    assert_eq!(sign_in.authority.as_deref(), std::str::from_utf8(PEM).ok());
    assert_eq!(
        app.state.status.lines.more.sign_in,
        Default::default(),
        "nothing stays"
    );
    let log = log(&world).join("\n");
    assert!(
        !log.contains("geheim") && !format!("{:?}", sent(&world)).contains("geheim"),
        "{log}"
    );
}

#[test]
fn cancel_keeps_nothing_and_a_sign_in_is_remembered_only_on_request() {
    let world = world();
    let mut app = tall(&world, Lang::En, "wifi", 1300.0);
    press(&mut app, Act::WifiJoin(0));
    type_field(&mut app, 0, "anna@uni.example");
    type_field(&mut app, 1, "geheim-genug");
    press(&mut app, Act::DialogCancel);
    assert!(app.state.dialog.is_none() && sent(&world).is_empty());
    press(&mut app, Act::WifiJoin(0));
    let typed = [0, 1].map(|n: usize| app.ui.text(app.view.dialog_fields[n]).unwrap());
    assert_eq!(typed, ["", ""], "the next question starts anew");
    type_field(&mut app, 0, "anna@uni.example");
    type_field(&mut app, 1, "geheim-genug");
    type_field(&mut app, 2, "radius.uni.example");
    toggle(&mut app, net(NetAct::SignInRemember), false);
    press(&mut app, Act::DialogOk);
    let (_, sign_in, remember) = sent(&world).pop().unwrap();
    assert_eq!(sign_in.identity, "anna@uni.example");
    assert!(!remember, "not by itself the next time");
}

#[test]
fn a_certificate_of_this_device_needs_its_key_and_no_password() {
    let world = world();
    let mut app = tall(&world, Lang::En, "wifi", 1500.0);
    press(&mut app, Act::WifiJoin(0));
    type_field(&mut app, 0, "device-7");
    type_field(&mut app, 1, "typed before");
    choose(&mut app, net(NetAct::SignInMethod), 3);
    assert_eq!(app.view.dialog_fields.len(), 3, "no password");
    type_field(&mut app, 1, "radius.uni.example");
    press(&mut app, Act::DialogOk);
    let both = "app.settings.signin.missing.certificate".to_owned();
    assert_eq!(wrong(&app), Some((None, both)));
    chosen(&world, &mut app, KeyFile::Certificate, ("device.crt", PEM));
    let locked = b"-----BEGIN ENCRYPTED PRIVATE KEY-----\nMII\n";
    chosen(&world, &mut app, KeyFile::Key, ("device.key", locked));
    let locked = "app.settings.signin.file.locked_key".to_owned();
    assert_eq!(wrong(&app), Some((None, locked)));
    let key = b"-----BEGIN PRIVATE KEY-----\nMII\n-----END PRIVATE KEY-----\n";
    chosen(&world, &mut app, KeyFile::Key, ("device.key", key));
    shot(&mut app, "ober-anmeldung-zertifikat-en");
    press(&mut app, Act::DialogOk);
    let (_, sign_in, _) = sent(&world).pop().unwrap();
    assert_eq!(sign_in.method, SignInMethod::Certificate);
    assert!(sign_in.password.is_none() && sign_in.key.is_some());
    assert_eq!(sign_in.domain.as_deref(), Some("radius.uni.example"));
}

#[test]
fn a_cable_gets_its_sign_in_and_loses_it_again() {
    for lang in LANGS {
        let world = world();
        let mut app = tall(&world, lang, "network", 1300.0);
        press(&mut app, Act::OpenPage(SubPage::NetRules));
        assert!(
            app.view.node(net(NetAct::CableRemove)).is_none(),
            "none is set"
        );
        press(&mut app, net(NetAct::Cable));
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-anmeldung-kabel-{}", lang.code()));
        type_field(&mut app, 0, "FIRMA\\anna");
        type_field(&mut app, 1, "geheim-genug");
        type_field(&mut app, 2, "radius.firma.example");
        press(&mut app, Act::DialogOk);
        assert!(app.state.dialog.is_none());
        let (ssid, sign_in, _) = sent(&world).pop().unwrap();
        assert_eq!((ssid, sign_in.identity.as_str()), (None, "FIRMA\\anna"));
        assert!(said(&mut app).contains("FIRMA\\anna"));

        // the switch says no: the page says why by itself
        world.borrow_mut().system.connect.rules.net.cable = Some(WiredSignIn {
            phase: SignInPhase::Failed,
            identity: Some("FIRMA\\anna".into()),
            problem: Some(SignInProblem::Expired),
            ..WiredSignIn::default()
        });
        app.poll().unwrap();
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-kabel-{}", lang.code()));
        press(&mut app, net(NetAct::CableRemove));
        assert_eq!(last(&world), "net.set_wired_sign_in None");
        assert!(app.view.node(net(NetAct::CableRemove)).is_none());
    }
}
