//! The Apps page's wired rows: the default-app row offers the launcher's candidates and
//! stores the chosen one; the removable-media row takes effect too (neither is disabled).

mod common;

use common::*;
use ultar_bus::messages::launcher::{Kind, Rest};
use ultar_bus::messages::settings::{
    ChoiceInfo, ItemInfo, ItemKind, RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::AppEntry;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::{Label, Tone, Widget};

fn wide(world: &Shared, lang: Lang, area: &str) -> App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        area,
    )
}

fn row(key: &str, kind: ItemKind, value: SettingValue) -> ItemInfo {
    let stem: Vec<&str> = key.split('.').filter(|s| *s != "<id>").collect();
    let stem = stem.join(".");
    ItemInfo {
        key: key.into(),
        label: Text::key(&format!("settings.{stem}.label")),
        description: Text::key(&format!("settings.{stem}.desc")),
        kind,
        value: value.clone(),
        default: value,
        risk: RiskInfo::Safe,
        scope: ScopeInfo::System,
        writable: true,
        pending: false,
        template: false,
    }
}

#[test]
fn the_default_app_rows_offer_the_launchers_candidates() {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        let apps = panels.iter_mut().find(|p| p.id == "apps").expect("apps");
        let media = ItemKind::Choice {
            choices: ["ask", "open_files", "nothing"]
                .iter()
                .map(|c| ChoiceInfo {
                    id: (*c).into(),
                    label: Text::key(&format!("settings.apps.removable_media.choice.{c}")),
                })
                .collect(),
        };
        apps.items = vec![
            row(
                "apps.default.web",
                ItemKind::Text {
                    format: "name".into(),
                },
                SettingValue::Text("browser".into()),
            ),
            row(
                "apps.removable_media",
                media,
                SettingValue::Text("ask".into()),
            ),
        ];
        w.system.candidates = vec![(Kind::Web, vec!["browser".into(), "store.web".into()])];
        w.system.apps = Some(vec![AppEntry {
            id: "org.ultar.files".into(),
            version: "0.8.0".into(),
            permissions: vec![("network".into(), true), ("background".into(), false)],
            rest: None,
        }]);
    }
    let mut app = wide(&world, Lang::En, "apps");
    // both rows take effect now: neither is disabled with the "not yet" note
    let web = app.view.node(Act::PanelItem(0)).expect("web row");
    let media = app.view.node(Act::PanelItem(1)).expect("media row");
    assert!(!app.ui.is_disabled(web) && !app.ui.is_disabled(media));
    // the web row is a choice of the launcher's candidates; pick the second (store.web)
    click(&mut app, web);
    assert!(app.ui.is_open(web), "the default app offers a list");
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    assert_eq!(
        log(&world).last().expect("a set"),
        "settings.set apps.default.web=Text(\"store.web\")"
    );
    assert_eq!(
        app.state.panel("apps").unwrap().items[0].value,
        SettingValue::Text("store.web".into())
    );
}

/// OFFEN-PLAN 4.1c: "Allow always" for the camera's microphone (asked in the system dialog by the
/// sound server) is a granted row under Apps and is taken back at the sound server, not at the
/// launcher; a launcher right of the same app still goes to the launcher.
#[test]
fn the_cameras_microphone_is_taken_back_at_the_sound_server() {
    let world = board_world(3, true);
    let mut apps = vec![AppEntry {
        id: "camera".into(),
        version: "0.2.0".into(),
        permissions: vec![("network".into(), true)],
        rest: None,
    }];
    ultar_settings::service::system::add_rows(
        &mut apps,
        "microphone",
        &["camera".into(), "gone".into()],
    );
    assert_eq!(
        apps.len(),
        1,
        "an app the launcher does not list gets no row"
    );
    assert_eq!(apps[0].permissions[1], ("microphone".into(), true));
    // twice is still one row
    ultar_settings::service::system::add_rows(&mut apps, "microphone", &["camera".into()]);
    assert_eq!(apps[0].permissions.len(), 2);
    world.borrow_mut().system.apps = Some(apps);
    let mut app = wide(&world, Lang::En, "apps");
    let mic = app
        .view
        .node(Act::AppRevoke(0, 1))
        .expect("microphone switch");
    assert!(
        !app.ui.is_disabled(mic),
        "a granted microphone can be taken back"
    );
    click(&mut app, mic);
    assert_eq!(
        log(&world).last().expect("a call"),
        "audio.forget_mic camera"
    );
    assert!(!app.state.more.apps[0].permissions[1].1);
    let net = app.view.node(Act::AppRevoke(0, 0)).expect("network switch");
    click(&mut app, net);
    assert_eq!(
        log(&world).last().expect("a call"),
        "launcher.revoke camera network"
    );
}

/// OFFEN-PLAN 7.10a: "Allow always" for the camera is a granted row under Apps and is taken
/// back at the camera service.
#[test]
fn the_camera_is_taken_back_at_the_camera_service() {
    let world = board_world(3, true);
    let mut apps = vec![AppEntry {
        id: "camera".into(),
        version: "0.2.0".into(),
        permissions: Vec::new(),
        rest: None,
    }];
    ultar_settings::service::system::add_rows(&mut apps, "camera", &["camera".into()]);
    assert_eq!(apps[0].permissions, [("camera".to_owned(), true)]);
    world.borrow_mut().system.apps = Some(apps);
    let mut app = wide(&world, Lang::De, "apps");
    let row = app.view.node(Act::AppRevoke(0, 0)).expect("camera switch");
    click(&mut app, row);
    assert_eq!(log(&world).last().expect("a call"), "camera.forget camera");
    assert!(!app.state.more.apps[0].permissions[0].1);
}

/// Whether each badge "costs power" has its sign.
fn costly(world: &Shared) -> Vec<bool> {
    let app = wide(world, Lang::Ar, "apps");
    let (mut found, mut open) = (Vec::new(), vec![app.ui.root()]);
    while let Some(id) = open.pop() {
        if let Some(Widget::Badge(badge)) = app.ui.widget(id) {
            let is_it = badge.label == Label::key("app.settings.apps.rest.badge");
            found.extend(is_it.then_some(badge.icon && badge.tone == Tone::Warning));
        }
        open.extend(app.ui.children(id));
    }
    found
}

/// OFFEN-PLAN 3.2c: apps without a window – the ones that wake too often first, each with what it
/// does; without any (or where no app is put to sleep) the page has no such card.
#[test]
fn apps_that_wake_too_often_are_named_before_those_that_stand_still() {
    let world = board_world(3, true);
    let entry = |id: &str, rest| AppEntry {
        id: id.into(),
        version: "1.0".into(),
        permissions: Vec::new(),
        rest,
    };
    let shows = |world: &Shared| {
        let mut app = wide(world, Lang::En, "apps");
        app.ui.layout();
        let tr = app.ui.translator().clone();
        let tree = app.ui.a11y_tree();
        let texts = tree
            .iter()
            .flat_map(|n| [&n.name, &n.value, &n.description])
            .flatten();
        let texts: Vec<String> = texts.map(|l| l.resolve(&tr).into_owned()).collect();
        let bare = |t: &String| t.replace(['\u{2068}', '\u{2069}'], "");
        texts.iter().map(bare).collect::<Vec<_>>()
    };
    let apps = vec![
        entry("pdf", Some((Rest::Asleep, 2))),
        entry("editor", Some((Rest::Awake, 0))),
        entry("terminal", Some((Rest::Throttled, 41))),
        entry("files", None),
    ];
    world.borrow_mut().system.apps = Some(apps);
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        if let Some(out) = std::env::var_os("ULTAR_TAFELN") {
            let name = format!("ober-apps-ruhe-{}.png", lang.code());
            let mut app = wide(&world, lang, "apps");
            write_png(&std::path::Path::new(&out).join(name), &mut app.ui);
        }
    }
    let texts = shows(&world);
    let at = |part: &str| texts.iter().position(|t| t.contains(part));
    let woke = at("Woke 41 times and keeps running").expect("the one that wakes too often");
    let still = at("Stands still until it is needed").expect("the one that sleeps");
    assert!(woke < still && at("Costs power").is_some());
    // (board SettingsAppsRest: with the sign of a warning, not by its colour alone)
    assert_eq!(costly(&world), [true]);
    assert_eq!(
        texts
            .iter()
            .filter(|t| t.contains("Stands still until"))
            .count(),
        1
    );
    world.borrow_mut().system.apps = Some(vec![entry("files", None)]);
    assert!(!shows(&world).iter().any(|t| t == "Apps in the background"));
}
