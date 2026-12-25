//! Settings › Notifications: what each app may do (draft boards *SettingsNotifyApps*,
//! *SettingsNotifyApp*; OFFEN-PLAN section D "settings without an effect"). Every installed app
//! stands there by the name a person knows with what holds for it, and has a page with its
//! five switches; what the notification service does with them is tested there
//! (`ultar-notifyd` `tests/settings.rs`).

mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::{phone, press, said, shot, tall, toggle, untranslated, LANGS};
use ultar_bus::messages::settings::{ItemInfo, ItemKind, RiskInfo, ScopeInfo, SettingValue};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::AppEntry;
use ultar_settings::state::SubPage;
use ultar_settings::App;
use ultar_ui::event::Key;

const AREA: &str = "notifications";
const LOCK: &str = "notifications.lock_screen.show";

/// The installed apps of the world: the places in the launcher's list.
const APPS: [&str; 4] = [
    "media",
    "phone",
    "foreign.deb-mousepad",
    "km-code-craft.appbuilder",
];
const MEDIA: usize = 0;
const PHONE: usize = 1;
const MOUSEPAD: usize = 2;

fn row(key: &str, name: &str, on: bool, template: bool) -> ItemInfo {
    ItemInfo {
        key: key.into(),
        label: Text::key(&format!("settings.{name}.label")),
        description: Text::key(&format!("settings.{name}.desc")),
        kind: ItemKind::Toggle,
        value: SettingValue::Flag(on),
        default: SettingValue::Flag(on),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::System,
        writable: true,
        pending: false,
        template,
    }
}

/// Four apps; the phone makes no sound, by the person's choice.
fn world() -> Shared {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let panel = panels.iter_mut().find(|p| p.id == AREA).expect("panel");
        panel.items.push(row(LOCK, LOCK, true, false));
        for (what, on) in [
            ("enabled", true),
            ("banner", true),
            ("sound", true),
            ("lock_screen", true),
            ("important", false),
        ] {
            let (key, name) = (
                format!("notifications.app.<id>.{what}"),
                format!("notifications.app.{what}"),
            );
            panel.items.push(row(&key, &name, on, true));
        }
        let own = "notifications.app.phone.sound";
        panel
            .items
            .push(row(own, "notifications.app.sound", false, false));
        let entry = |id: &str| AppEntry {
            id: id.into(),
            version: "1.0.0".into(),
            permissions: Vec::new(),
            rest: None,
        };
        w.system.apps = Some(APPS.map(entry).to_vec());
    }
    world
}

fn open(world: &Shared, lang: Lang, app: usize) -> App {
    let mut window = tall(world, lang, AREA, 1000.0);
    press(&mut window, Act::OpenPage(SubPage::NotifyApp(app)));
    assert_eq!(window.state.sub, SubPage::NotifyApp(app));
    window
}

/// (on, usable) of switch `n` of the open page.
fn switch(app: &mut App, n: usize) -> (bool, bool) {
    let id = node(app, Act::NotifyApp(n));
    let tree = app.ui.a11y_tree();
    let found = tree.iter().find(|a| a.id == id && a.part.is_none());
    let found = found.expect("switch");
    (found.state.checked == Some(true), !found.state.disabled)
}

#[test]
fn every_app_is_listed_by_its_name_with_what_holds_for_it() {
    let world = world();
    for (lang, names) in [
        (Lang::Ar, ["الوسائط", "الهاتف", "Mousepad", "Appbuilder"]),
        (Lang::De, ["Medien", "Telefon", "Mousepad", "Appbuilder"]),
        (Lang::En, ["Media", "Phone", "Mousepad", "Appbuilder"]),
    ] {
        let mut app = tall(&world, lang, AREA, 1000.0);
        assert!(
            untranslated(&mut app).is_empty(),
            "{:?}",
            untranslated(&mut app)
        );
        let page = said(&mut app);
        for name in names {
            assert!(page.contains(name), "{lang:?} {name}: {page}");
        }
        // no raw id anywhere
        for raw in ["foreign.", "km-code-craft", "<id>", "notifications."] {
            assert!(!page.contains(raw), "{lang:?}: {raw} in {page}");
        }
        let tr = app.ui.translator().clone();
        let count = |app: &mut App, key: &str| {
            let text = tr.t(key).into_owned();
            said(app).lines().filter(|l| **l == text).count()
        };
        assert_eq!(count(&mut app, "app.settings.notify.state.silent"), 1);
        assert_eq!(count(&mut app, "app.settings.notify.state.on"), 3);
        shot(
            &mut app,
            &format!("ober-benachrichtigungen-apps-{}", lang.code()),
        );
    }
}

#[test]
fn a_switch_holds_for_this_app_alone() {
    let world = world();
    for lang in LANGS {
        let mut app = open(&world, lang, PHONE);
        assert!(untranslated(&mut app).is_empty());
        assert_eq!(switch(&mut app, 2), (false, true), "no sound, as stored");
        let name = app.ui.translator().t("app.settings.app.phone").into_owned();
        assert!(said(&mut app).contains(&name), "{lang:?}");
        shot(
            &mut app,
            &format!("ober-benachrichtigungen-app-{}", lang.code()),
        );
    }
    let mut app = open(&world, Lang::De, PHONE);
    toggle(&mut app, Act::NotifyApp(1), false);
    let stored = "settings.set notifications.app.phone.banner=Flag(false)";
    assert_eq!(last(&world), stored);
    assert_eq!(switch(&mut app, 1), (false, true));
    press(&mut app, Act::PageBack);
    let page = said(&mut app);
    assert!(page.contains("Nur in der Liste"), "{page}");
    // the others stay as they were
    let on = page.lines().filter(|l| *l == "An").count();
    assert_eq!(on, 3, "{page}");
    // a program from another system has a key of its own
    press(&mut app, Act::OpenPage(SubPage::NotifyApp(MOUSEPAD)));
    toggle(&mut app, Act::NotifyApp(4), true);
    let stored = "settings.set notifications.app.foreign-deb-mousepad.important=Flag(true)";
    assert_eq!(last(&world), stored);
}

#[test]
fn an_app_that_may_send_nothing_has_nothing_else_to_choose() {
    let world = world();
    let mut app = open(&world, Lang::En, MEDIA);
    for n in 0..5 {
        assert!(switch(&mut app, n).1, "{n}");
    }
    toggle(&mut app, Act::NotifyApp(0), false);
    assert_eq!(switch(&mut app, 0), (false, true));
    for n in 1..5 {
        assert!(!switch(&mut app, n).1, "{n}");
    }
    // what was chosen before is still there when it may send again
    toggle(&mut app, Act::NotifyApp(0), true);
    assert_eq!(switch(&mut app, 1), (true, true));
}

#[test]
fn a_lock_screen_without_notifications_is_said_at_its_switch() {
    let world = world();
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let items = panels.iter_mut().flat_map(|p| p.items.iter_mut());
        for item in items.filter(|i| i.key == LOCK) {
            item.value = SettingValue::Flag(false);
        }
    }
    let mut app = open(&world, Lang::De, MEDIA);
    assert_eq!(switch(&mut app, 3), (true, false));
    assert!(switch(&mut app, 1).1);
    assert!(said(&mut app).contains("zeigt derzeit gar keine Benachrichtigungen"));
}

#[test]
fn a_refused_change_is_said_and_the_switch_shows_what_holds() {
    let world = world();
    let mut app = open(&world, Lang::De, MEDIA);
    world.borrow_mut().refuse = Some(Text::key("app.settings.error.unavailable"));
    let said_before = app.toasts_shown();
    toggle(&mut app, Act::NotifyApp(2), false);
    assert_eq!(app.toasts_shown(), said_before + 1);
    assert_eq!(switch(&mut app, 2), (true, true));
}

/// With the keyboard alone: the switch keeps the focus after it was used, so the next key goes
/// where the last one went.
#[test]
fn the_keyboard_stays_on_the_switch_it_used() {
    let world = world();
    let mut app = open(&world, Lang::En, MEDIA);
    let banner = node(&app, Act::NotifyApp(1));
    app.ui.focus(banner).unwrap();
    key(&mut app, Key::Space);
    assert_eq!(switch(&mut app, 1), (false, true));
    let focused = app.ui.focused().and_then(|n| app.view.act(n));
    assert_eq!(focused, Some(Act::NotifyApp(1)));
    key(&mut app, Key::Space);
    assert_eq!(switch(&mut app, 1), (true, true));
}

#[test]
fn an_app_removed_meanwhile_is_said_and_the_way_back_stays() {
    let world = world();
    let mut app = open(&world, Lang::De, MOUSEPAD);
    app.state.more.apps.truncate(1);
    // the window is built again
    app.ui.set_size(content_size(1300.0, 900.0)).unwrap();
    app.resized().unwrap();
    assert!(said(&mut app).contains("nicht mehr installiert"));
    assert!(app.view.node(Act::NotifyApp(0)).is_none());
    press(&mut app, Act::PageBack);
    assert_eq!(app.state.sub, SubPage::None);
}

#[test]
fn a_phone_shows_both_pages() {
    let world = world();
    for lang in LANGS {
        let mut app = phone(&world, lang, AREA, 900.0);
        shot(
            &mut app,
            &format!("ober-benachrichtigungen-apps-handy-{}", lang.code()),
        );
        press(&mut app, Act::OpenPage(SubPage::NotifyApp(PHONE)));
        assert_eq!(switch(&mut app, 2), (false, true));
        shot(
            &mut app,
            &format!("ober-benachrichtigungen-app-handy-{}", lang.code()),
        );
    }
}
