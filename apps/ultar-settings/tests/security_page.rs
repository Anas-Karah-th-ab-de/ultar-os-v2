//! Privacy & security (UI plan §3.3, rule R8; scenarios S24, S17): a line is ✓ only when the
//! system proved it; allowed unsigned packages are a task with "Forbid again", which sets the
//! setting back; "What changed?" – its own page in the group Security, reached from Privacy
//! by a link (not shown twice) – lists settingsd's changes and takes one back.

mod common;

use common::*;
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::settings::{ItemInfo, ItemKind, RiskInfo, ScopeInfo, SettingValue};
use ultar_bus::messages::settings_history::{HistoryEntry, Subject};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

fn unsigned_row(on: bool) -> ItemInfo {
    ItemInfo {
        key: "privacy.allow_unsigned_packages".into(),
        label: Text::key("settings.privacy.allow_unsigned_packages.label"),
        description: Text::key("settings.privacy.allow_unsigned_packages.desc"),
        kind: ItemKind::Toggle,
        value: SettingValue::Flag(on),
        default: SettingValue::Flag(false),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::System,
        writable: true,
        pending: false,
        template: false,
    }
}

fn world(unsigned: bool) -> Shared {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let privacy = panels
            .iter_mut()
            .find(|p| p.id == "privacy")
            .expect("privacy");
        privacy.items.push(unsigned_row(unsigned));
    }
    world
}

fn page(world: &Shared) -> App {
    open(world, "privacy")
}

fn history(world: &Shared) -> App {
    open(world, "history")
}

fn open(world: &Shared, area: &str) -> App {
    app(
        world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        area,
    )
}

/// The history is one page: Privacy links to it and lists no change itself; the link opens
/// it, and the sidebar marks it under Security.
#[test]
fn privacy_links_to_the_history_and_does_not_repeat_it() {
    let world = world(false);
    world.borrow_mut().system.security.0 = vec![HistoryEntry {
        id: 3,
        at: 1_796_000_000,
        key: "privacy.location".into(),
        old: SettingValue::Flag(true),
        new: SettingValue::Flag(false),
        by: "app.settings".into(),
        subject: Subject::Setting,
    }];
    let mut app = page(&world);
    assert!(app.view.node(Act::HistoryUndo(0)).is_none(), "not repeated");
    let link = app
        .view
        .node(Act::OpenHistory)
        .expect("the way to the history");
    click(&mut app, link);
    assert_eq!(
        ultar_settings::areas::AREAS[app.state.area].id,
        "history",
        "the history page"
    );
    assert!(app.view.node(Act::HistoryUndo(0)).is_some(), "listed there");
    let group = ultar_settings::areas::group_of(app.state.area);
    assert_eq!(
        group.map(|g| ultar_settings::areas::GROUPS[g].id),
        Some("security")
    );
}

/// S24: allowed unsigned packages – the line offers "Forbid again", which sets the setting
/// back; nothing unproven is called checked.
#[test]
fn s24_unsigned_packages_are_a_task_with_its_button() {
    let world = world(true);
    let mut app = page(&world);
    let forbid = app
        .view
        .node(Act::ForbidUnsigned)
        .expect("the task's button");
    assert!(
        app.view.node(Act::OpenUpdates).is_none(),
        "the updater said nothing"
    );
    click(&mut app, forbid);
    assert!(log(&world)
        .iter()
        .any(|l| l == "settings.set privacy.allow_unsigned_packages=Flag(false)"));
    assert!(
        app.view.node(Act::ForbidUnsigned).is_none(),
        "done: no task any more"
    );
    let inputs = ultar_settings::update::security::inputs(&app.state);
    assert_eq!(inputs.unsigned_allowed, Some(false));
    assert_eq!(inputs.facts, None, "no report: encryption stays unknown");
}

/// The row of the provider of time stamps, empty as delivered; its place on the page.
fn provider_row(world: &Shared) -> usize {
    let mut item = unsigned_row(false);
    item.key = "privacy.time_stamp".into();
    item.label = Text::key("settings.privacy.time_stamp.label");
    item.description = Text::key("settings.privacy.time_stamp.desc");
    let format = "web".to_owned();
    item.kind = ItemKind::Text { format };
    item.value = SettingValue::Text(String::new());
    item.default = item.value.clone();
    let mut w = world.borrow_mut();
    let mut panels = w.panels.as_mut().expect("panels").iter_mut();
    let privacy = panels.find(|p| p.id == "privacy").expect("privacy");
    privacy.items.push(item);
    privacy.items.len() - 1
}

/// A provider without TLS is taken, many have no other address – and the page says below the
/// field what can happen then, in every language, until the address is another one. It is seen
/// without scrolling, also where the field stood at the lower edge (phone).
#[test]
fn a_provider_without_tls_is_warned_about() {
    let (desk, phone) = (
        content_size(1440.0, 900.0),
        ultar_ui::Size::new(360.0, 800.0),
    );
    let warns = |app: &mut App| {
        let tr = app.ui.translator().clone();
        let tree = app.ui.a11y_tree().into_iter();
        let said = tree.flat_map(|n| [n.name, n.value]).flatten();
        let said: Vec<String> = said.map(|l| l.resolve(&tr).into_owned()).collect();
        let says = |key: &str| said.iter().any(|t| t.contains(&*tr.t(key)));
        let title = says("app.settings.time_stamp.plain");
        assert_eq!(title, says("app.settings.time_stamp.plain.sub"));
        title
    };
    for (lang, size) in [(Lang::De, desk), (Lang::En, desk), (Lang::Ar, phone)] {
        let world = world(false);
        let index = provider_row(&world);
        let mut app = app(&world, lang, ThemeKind::Light, size, "privacy");
        assert!(!warns(&mut app), "{lang:?}: none is entered");
        for (address, plain) in [
            ("http://stamp.example/tsr", true),
            ("https://stamp.example/tsr", false),
            ("http://stamp.example/tsr", true),
            ("", false),
        ] {
            let field = node(&app, Act::PanelItem(index));
            app.ui.scroll_into_view(field).expect("scrolls");
            app.ui.set_text(field, "").expect("text");
            app.ui.focus(field).expect("focus");
            type_text(&mut app, address);
            key(&mut app, ultar_ui::event::Key::Enter);
            let stored = format!("settings.set privacy.time_stamp=Text({address:?})");
            assert_eq!(last(&world), stored);
            assert_eq!(warns(&mut app), plain, "{lang:?}: {address:?}");
            let Some((_, bar)) = app.view.warning.filter(|_| plain) else {
                assert!(!plain, "{lang:?}: nothing to scroll to");
                continue;
            };
            let page = app.view.main.expect("page");
            let nodes = [page, node(&app, Act::PanelItem(index)), bar];
            let [page, field, bar] = nodes.map(|n| app.ui.rect(n).expect("laid out"));
            let seen = field.y >= page.y && bar.bottom() <= page.bottom();
            assert!(seen, "{lang:?}: {page:?} {field:?} {bar:?}");
            if let Ok(dir) = std::env::var("ULTAR_SETTINGS_OUT") {
                let name = format!("f1-zeitstempel-http-{}.png", lang.code());
                write_png(&std::path::Path::new(&dir).join(name), &mut app.ui);
            }
        }
    }
}

/// The provider of time stamps for digital signatures (OFFEN-PLAN 11.3) is a field like any
/// other: delivered empty, typed from left to right in every language, stored with Enter – also
/// when it is there already, which is how the person enters it anew. `ULTAR_SETTINGS_OUT=<dir>`
/// writes pictures of the page.
#[test]
fn the_provider_of_time_stamps_is_entered_on_the_privacy_page() {
    let phone = ultar_ui::Size::new(360.0, 800.0);
    for (lang, size) in [(Lang::De, content_size(1440.0, 900.0)), (Lang::Ar, phone)] {
        let world = world(false);
        let index = provider_row(&world);
        let mut app = app(&world, lang, ThemeKind::Light, size, "privacy");
        let field = node(&app, Act::PanelItem(index));
        app.ui.scroll_into_view(field).expect("scrolls");
        click(&mut app, field);
        type_text(&mut app, "https://stamp.example/tsr");
        if let Ok(dir) = std::env::var("ULTAR_SETTINGS_OUT") {
            let name = format!("zeitstempel-{}-{}.png", lang.code(), size.w);
            write_png(&std::path::Path::new(&dir).join(name), &mut app.ui);
        }
        key(&mut app, ultar_ui::event::Key::Enter);
        let stored = "settings.set privacy.time_stamp=Text(\"https://stamp.example/tsr\")";
        assert_eq!(last(&world), stored);
        let field = node(&app, Act::PanelItem(index));
        app.ui.focus(field).expect("focus");
        key(&mut app, ultar_ui::event::Key::Enter);
        let sets = log(&world).into_iter().filter(|l| l == stored).count();
        assert_eq!(sets, 2, "{lang:?}: entered anew");
    }
}

/// S25 (Settings part): only reported facts are proven.
#[test]
fn reported_facts_are_proven_and_only_those() {
    let world = world(false);
    world.borrow_mut().system.security.1 = Some(SecurityFacts {
        encrypted: Some(true),
        boot_verified: None,
        firewall: None,
        ..SecurityFacts::default()
    });
    let app = page(&world);
    let lines = ultar_bus::messages::security::overview(&ultar_settings::update::security::inputs(
        &app.state,
    ));
    use ultar_bus::messages::security::{Check, Verdict};
    assert!(lines.contains(&(Check::Encryption, Verdict::Proven)));
    assert!(lines.contains(&(Check::BootChain, Verdict::Unknown)));
    assert!(lines.contains(&(Check::UnsignedPackages, Verdict::Proven)));
}

/// S17: "What changed?" lists the changes; "Take back" asks settingsd to undo exactly that
/// one and the row shows the value from before.
#[test]
fn s17_a_change_is_listed_and_taken_back() {
    let world = world(false);
    world.borrow_mut().system.security.0 = vec![HistoryEntry {
        id: 7,
        at: 1_796_000_000,
        key: "privacy.location".into(),
        old: SettingValue::Flag(true),
        new: SettingValue::Flag(false),
        by: "system.agentd".into(),
        subject: Subject::Setting,
    }];
    let mut app = history(&world);
    let undo = app.view.node(Act::HistoryUndo(0)).expect("take back");
    click(&mut app, undo);
    assert!(log(&world).iter().any(|l| l == "settings.undo 7"));
    // the board world lists location on this page (a setting that takes effect, UI-UMBAU B4)
    let location = app
        .state
        .panel("privacy")
        .and_then(|p| p.items.iter().find(|i| i.key == "privacy.location"))
        .map(|i| i.value.clone());
    assert_eq!(location, Some(SettingValue::Flag(true)));
}

/// S17: a granted right is taken back where it is managed (launcher.revoke, Settings' own
/// right); an installed app is only named – removing it asks the person under Apps.
#[test]
fn s17_a_right_is_taken_back_and_an_installation_only_named() {
    let world = world(false);
    let entry = |id, key: &str, subject| HistoryEntry {
        id,
        at: 1_796_000_000,
        key: key.into(),
        old: SettingValue::Flag(false),
        new: SettingValue::Flag(true),
        by: "system.shell".into(),
        subject,
    };
    world.borrow_mut().system.security.0 = vec![
        entry(
            9,
            "network",
            Subject::Permission {
                app: "notes".into(),
            },
        ),
        entry(8, "notes", Subject::App),
    ];
    let mut app = history(&world);
    assert!(
        app.view.node(Act::HistoryUndo(1)).is_none(),
        "no take back for an app"
    );
    let undo = app
        .view
        .node(Act::HistoryUndo(0))
        .expect("take back the right");
    click(&mut app, undo);
    let log = log(&world);
    assert!(
        log.iter().any(|l| l == "launcher.revoke notes network"),
        "{log:?}"
    );
    assert!(!log.iter().any(|l| l.starts_with("settings.undo")));
}
