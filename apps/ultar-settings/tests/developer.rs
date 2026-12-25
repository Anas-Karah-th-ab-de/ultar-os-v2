//! Sharing › Developer access (OFFEN-PLAN 7.6a): the keys that may sign in over SSH – listed,
//! allowed and taken back, each change only after the system dialog.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::ssh::{KeyInfo, SshState};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::{DialogPurpose, SubPage};
use ultar_settings::App;

const LINE: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8g pc-werkstatt";
const PAGE: Act = Act::OpenPage(SubPage::Developer);

fn key(n: u32, comment: &str, fixed: bool) -> KeyInfo {
    KeyInfo {
        fingerprint: format!("SHA256:{n}pXq0H3v8Yw7sLk2mR5tB1cZ9dF4gJ6nQ0uE7iA3xO"),
        comment: comment.into(),
        fixed,
    }
}

fn world() -> Shared {
    let world = groups_world::world();
    {
        let ssh = &mut world.borrow_mut().system.accounts.ssh;
        ssh.state = Some(SshState { on: true, keys: 3 });
        ssh.keys = vec![
            key(1, "abbild", true),
            key(2, "anna@laptop", false),
            key(3, "", false),
        ];
    }
    world
}

fn page(world: &Shared, lang: Lang) -> App {
    let mut app = tall(world, lang, "sharing", 1100.0);
    press(&mut app, PAGE);
    app
}

#[test]
fn the_keys_are_listed_and_a_key_of_the_system_stays() {
    for lang in LANGS {
        let mut app = page(&world(), lang);
        let said = said(&mut app);
        for shown in ["anna@laptop", "abbild", "SHA256:2pXq0H3v8Yw7"] {
            assert!(said.contains(shown), "{lang:?}: {shown}\n{said}");
        }
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        assert!(app.view.node(Act::SshRemove(0)).is_none(), "of the system");
        assert!(app.view.node(Act::SshRemove(1)).is_some());
        assert!(app.view.node(Act::SshRemove(2)).is_some());
        shot(&mut app, &format!("ober-entwicklerzugang-{}", lang.code()));
    }
    // the switch of the access is on the page as well
    let app = page(&world(), Lang::En);
    let ssh = app.state.panel("sharing").unwrap().items.iter();
    let row = ssh.clone().position(|i| i.key == "sharing.ssh").unwrap();
    assert!(app.view.node(Act::PanelItem(row)).is_some());
}

#[test]
fn a_key_is_allowed_only_after_the_system_dialog() {
    let world = world();
    let mut app = page(&world, Lang::De);
    press(&mut app, Act::SshAdd);
    let purpose = app.state.dialog.as_ref().map(|d| d.purpose);
    assert_eq!(purpose, Some(DialogPurpose::SshKey));
    let calls = log(&world).len();
    type_field(&mut app, 0, "mein Kennwort");
    press(&mut app, Act::DialogOk);
    let bad = Some("app.settings.developer.error.bad_key".to_owned());
    assert_eq!(dialog_error(&app), bad);
    assert_eq!(log(&world).len(), calls, "nothing was asked");

    type_field(&mut app, 0, LINE);
    press(&mut app, Act::DialogOk);
    assert!(app.state.dialog.is_none());
    assert_eq!(last(&world), format!("ssh.add_key {LINE}"));
    app.poll().unwrap();
    assert_eq!(app.state.more.developer.keys.len(), 3, "nobody confirmed");
    let waits = said(&mut app);
    assert!(
        waits.contains("Wartet auf die Bestätigung im Systemdialog"),
        "{waits}"
    );
    // one question at a time
    press(&mut app, Act::SshRemove(1));
    assert_eq!(last(&world), format!("ssh.add_key {LINE}"));

    world.borrow_mut().system.accounts.ssh.answer = Some(true);
    let toasts = app.toasts_shown();
    app.poll().unwrap();
    assert_eq!(app.state.more.developer.keys.len(), 4);
    assert!(said(&mut app).contains("pc-werkstatt"));
    assert_eq!(app.toasts_shown(), toasts + 1);
    assert_eq!(app.state.more.developer.asking, None);
}

#[test]
fn a_key_goes_after_the_yes_and_stays_after_the_no() {
    let world = world();
    let mut app = page(&world, Lang::En);
    world.borrow_mut().system.accounts.ssh.answer = Some(false);
    press(&mut app, Act::SshRemove(1));
    let fingerprint = key(2, "", false).fingerprint;
    assert_eq!(last(&world), format!("ssh.remove_key {fingerprint}"));
    let toasts = app.toasts_shown();
    app.poll().unwrap();
    assert_eq!(app.toasts_shown(), toasts + 1, "it says that nobody agreed");
    assert_eq!(app.state.more.developer.keys.len(), 3);

    world.borrow_mut().system.accounts.ssh.answer = Some(true);
    press(&mut app, Act::SshRemove(1));
    app.poll().unwrap();
    let left = &app.state.more.developer.keys;
    assert!(left.len() == 2 && left.iter().all(|k| k.fingerprint != fingerprint));
}

#[test]
fn the_page_opens_by_its_address_and_goes_back_to_sharing() {
    let world = world();
    let mut app = tall(&world, Lang::Ar, "displays", 900.0);
    app.open_address(Some("settings://sharing/developer"))
        .unwrap();
    assert_eq!(app.state.sub, SubPage::Developer);
    assert!(app.view.node(Act::SshAdd).is_some());
    pages_world::press(&mut app, Act::PageBack);
    assert_eq!(app.state.sub, SubPage::None);
    assert!(app.view.node(PAGE).is_some());
    // Escape does the same
    press(&mut app, PAGE);
    common::key(&mut app, ultar_ui::event::Key::Escape);
    assert_eq!(app.state.sub, SubPage::None);

    // a device without the access has no way there
    world.borrow_mut().system.accounts.ssh.state = None;
    let app = tall(&world, Lang::Ar, "sharing", 900.0);
    assert!(app.view.node(PAGE).is_none());
}

#[test]
fn a_phone_shows_the_page_too() {
    let mut app = phone(&world(), Lang::Ar, "sharing", 1400.0);
    press(&mut app, PAGE);
    assert!(app.view.node(Act::SshAdd).is_some());
    assert_eq!(untranslated(&mut app), Vec::<String>::new());
    shot(&mut app, "ober-entwicklerzugang-handy");
}
