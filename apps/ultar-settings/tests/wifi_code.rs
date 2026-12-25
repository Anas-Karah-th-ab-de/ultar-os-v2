//! Settings › Wi-Fi opened with a network the camera read from a QR code
//! (`settings://wifi/join?…`, OFFEN-PLAN 9.11): the person sees which network it is and says yes
//! before anything is joined; the password of the code goes into the dialog's field and nowhere
//! else.

mod common;

use common::*;
use ultar_bus::messages::net::{
    JoinOutcome, LinkKind, LinkState, NetCode, NetLink, NetState, NetworkInfo, WifiSecurity,
};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::DialogPurpose;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

/// A laptop whose Wi-Fi sees one network.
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
        w.system.connect.networks = Some(vec![NetworkInfo {
            ssid: "home".into(),
            bssid: "aa:bb:cc:dd:ee:01".into(),
            signal_percent: 70,
            frequency_mhz: 2412,
            security: WifiSecurity::Wpa2Personal,
            known: false,
            joinable: true,
            connected: false,
        }]);
        w.system.connect.known = Some(Vec::new());
    }
    world
}

/// Settings on another page, asked to open the address of the code `text`.
fn scanned(world: &Shared, text: &str) -> App {
    let size = content_size(1024.0, 768.0);
    let mut app = app(world, Lang::En, ThemeKind::Dark, size, "displays");
    let link = NetCode::from_code(text).and_then(|c| c.link());
    app.open_address(link.as_deref()).unwrap();
    app
}

fn press(app: &mut App, act: Act) {
    let n = app.view.node(act);
    let n = n.unwrap_or_else(|| panic!("{act:?} not shown"));
    app.ui.focus(n).expect("focus");
    key(app, Key::Space);
}

fn purpose(app: &App) -> Option<DialogPurpose> {
    app.state.dialog.as_ref().map(|d| d.purpose)
}

fn field(app: &App, i: usize) -> String {
    let f = app.view.dialog_fields[i];
    app.ui.text(f).unwrap().to_owned()
}

fn joins(world: &Shared) -> Vec<String> {
    let all = log(world).into_iter();
    all.filter(|l| l.starts_with("net.join")).collect()
}

/// Whether the window shows this text.
fn shows(app: &mut App, label: Label) -> bool {
    let tree = app.ui.a11y_tree();
    tree.iter().any(|n| n.name.as_ref() == Some(&label))
}

/// The dialog's sentence about the network `name`.
fn about(word: &str, name: &str) -> Label {
    let key = format!("app.settings.wifi.join.{word}");
    Label::key_with(&key, &[("name", name)])
}

#[test]
fn a_scanned_network_is_asked_about_with_its_password_in_the_field() {
    let world = laptop();
    let mut app = scanned(&world, "WIFI:T:WPA;S:home;P:correct horse;;");
    assert_eq!(purpose(&app), Some(DialogPurpose::WifiJoin));
    assert!(shows(&mut app, about("code", "home")));
    assert_eq!(field(&app, 0), "correct horse");
    assert!(joins(&world).is_empty(), "nothing before the person's yes");
    assert!(!format!("{:?}", app.state).contains("correct horse"));
    press(&mut app, Act::DialogOk);
    let sent = "net.join home password=yes remember=true";
    assert_eq!(joins(&world), [sent]);
    let secret = world.borrow().system.connect.joins[0].1.clone();
    assert_eq!(secret.as_ref().map(|s| s.expose()), Some("correct horse"));
    assert_eq!(purpose(&app), None, "connected");
    // counter-check: "Cancel" joins nothing
    let world = laptop();
    let mut app = scanned(&world, "WIFI:T:WPA;S:home;P:correct horse;;");
    press(&mut app, Act::DialogCancel);
    assert_eq!(purpose(&app), None);
    assert!(joins(&world).is_empty());
}

#[test]
fn a_code_without_the_password_leaves_it_to_the_person() {
    let world = laptop();
    let mut app = scanned(&world, "WIFI:T:WPA;S:home;;");
    assert_eq!(purpose(&app), Some(DialogPurpose::WifiJoin));
    assert!(shows(&mut app, about("text", "home")));
    assert_eq!(field(&app, 0), "");
    press(&mut app, Act::DialogOk);
    assert!(joins(&world).is_empty(), "the password is asked for");
}

/// An open network has nothing to type: a question with "Cancel" in focus, and what went wrong is
/// said in it. One that asks for a password after all gets the field.
#[test]
fn an_open_network_is_a_question_and_cancel_has_the_focus() {
    let world = laptop();
    world.borrow_mut().system.connect.join_answer = Some(JoinOutcome::NotFound);
    let mut app = scanned(&world, "WIFI:T:nopass;S:Gast;;");
    assert_eq!(purpose(&app), Some(DialogPurpose::WifiJoin));
    assert!(shows(&mut app, about("open", "Gast")));
    assert!(app.view.dialog_fields.is_empty(), "nothing to type");
    assert_eq!(app.ui.focused(), app.view.node(Act::DialogCancel));
    press(&mut app, Act::DialogOk);
    let sent = "net.join Gast password=no remember=true";
    assert_eq!(joins(&world), [sent]);
    let reason = Label::key("app.settings.wifi.join.not_found");
    assert!(shows(&mut app, reason));
    world.borrow_mut().system.connect.join_answer = Some(JoinOutcome::PasswordNeeded);
    press(&mut app, Act::DialogOk);
    assert_eq!(app.view.dialog_fields.len(), 1, "it is not open after all");
    world.borrow_mut().system.connect.join_answer = None;
    let f = app.view.dialog_fields[0];
    click(&mut app, f);
    type_text(&mut app, "typed by hand");
    press(&mut app, Act::DialogOk);
    let sent = "net.join Gast password=yes remember=true";
    assert_eq!(joins(&world).last().map(String::as_str), Some(sent));
    assert_eq!(purpose(&app), None);
}

#[test]
fn a_hidden_network_comes_with_its_name_security_and_password() {
    let world = laptop();
    let mut app = scanned(&world, "WIFI:T:WPA3;S:attic;P:attic-password;H:true;;");
    assert_eq!(purpose(&app), Some(DialogPurpose::WifiHidden));
    assert_eq!(field(&app, 0), "attic");
    assert_eq!(field(&app, 1), "attic-password");
    press(&mut app, Act::DialogOk);
    let sent = "net.join_hidden attic Wpa3Personal password=yes remember=true";
    assert_eq!(joins(&world), [sent]);
}

/// While a network is being joined a code is not taken: the running join keeps its dialog.
#[test]
fn a_code_waits_for_nobody_while_a_join_runs() {
    let world = laptop();
    world.borrow_mut().system.connect.join_running = true;
    let mut app = scanned(&world, "WIFI:T:WPA;S:home;P:correct horse;;");
    press(&mut app, Act::DialogOk);
    assert_eq!(joins(&world).len(), 1);
    let link = NetCode::from_code("WIFI:S:Gast;;").and_then(|c| c.link());
    app.open_address(link.as_deref()).unwrap();
    let running = app.state.status.wifi.join_running();
    assert_eq!(running, Some("home"));
    assert_eq!(joins(&world).len(), 1);
}
