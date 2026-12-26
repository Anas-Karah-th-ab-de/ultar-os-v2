//! Nothing is cut off (finding on a device, 24.12.2026: the question before removing an app ran
//! out of its dialog, a long description ended at the edge of the window, card texts ended
//! without "…"): every page, state and question of the Store in Arabic, English and German, in
//! a window and on a phone, with texts as long as a real catalogue has them. What is drawn is
//! audited (`ultar_ui::audit`), and every control lies inside the window and its dialog.

mod common;

use common::{
    error_store, loading_store, no_space_just_now, no_space_numbers, no_space_store, offline_store,
    ready_store, Scene, COMPACT, WIDE,
};
use ultar_store::action::{StoreAction, StoreEvent};
use ultar_store::catalog::{CatalogApp, Loc};
use ultar_store::error::{BackendError, StoreError};
use ultar_store::state::{Area, InstalledApp, Store};
use ultar_store::versions::{AppHistory, HistoryLine, VersionEvent};
use ultar_ui::audit;
use ultar_ui::geom::Rect;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{A11yNode, Role};
use ultar_ui::widgets::Label;
use ultar_ui::{Lang, Size};

const LANGS: [Lang; 3] = [Lang::Ar, Lang::En, Lang::De];
/// The board's window, a smaller one, a phone.
const SIZES: [Size; 3] = [WIDE, Size::new(960.0, 640.0), COMPACT];

fn long() -> Loc {
    let de = "Für Entwickler: prüft ultar-app.toml, packt das Programm mit seinen Dateien und \
              unterschreibt es mit deinem eigenen Schlüssel; danach liegt es im Ordner Ausgabe.";
    let en = "For developers: checks ultar-app.toml, packs the program with its files and signs \
              it with your own key; afterwards it lies in the folder Output.";
    let ar = "للمطوّرين: يفحص ultar-app.toml ويحزم البرنامج مع ملفاته ويوقّعه بمفتاحك الخاص، \
              ثم تجده في مجلد المخرجات جاهزاً للتثبيت على أجهزتك الأخرى.";
    Loc {
        ar: ar.into(),
        en: en.into(),
        de: Some(de.into()),
    }
}

/// Every app of the catalogue gets the long texts.
fn with_long_texts(mut store: Store) -> Store {
    let apps = store.catalog.data.iter_mut().flat_map(|d| &mut d.apps);
    for app in apps {
        let app: &mut CatalogApp = app;
        app.summary = long();
        app.description = long();
        for permission in &mut app.permissions {
            permission.reason = long();
        }
    }
    store
}

fn acted(mut store: Store, actions: &[StoreAction]) -> Store {
    for action in actions {
        store.act(action.clone());
    }
    store
}

fn open(app: &str) -> StoreAction {
    StoreAction::Open(app.into())
}

/// The installation of `media` runs; its events so far.
fn installing(events: Vec<StoreEvent>) -> Store {
    let install = StoreAction::Install("media".into());
    let mut store = acted(with_long_texts(ready_store()), &[open("media"), install]);
    for event in events {
        store.event(event);
    }
    store
}

fn percent(percent: Option<f32>) -> StoreEvent {
    StoreEvent::Progress {
        app: "media".into(),
        percent,
    }
}

/// The page of `media`: 1.4.2 is installed, 1.4.1 kept.
fn with_versions() -> Store {
    let mut store = with_long_texts(ready_store());
    store.installed.push(InstalledApp {
        id: "media".into(),
        version: "1.4.2".into(),
        size: Some(38 << 20),
        last_used_ms: None,
    });
    let line = |at, event, version: &str| HistoryLine {
        at,
        event,
        version: version.into(),
    };
    store.act(open("media"));
    store.event(StoreEvent::History(AppHistory {
        app: "media".into(),
        lines: vec![
            line(1_795_000_000, VersionEvent::Installed, "1.4.1"),
            line(1_797_700_000, VersionEvent::Updated, "1.4.2"),
        ],
        rollback: Some("1.4.1".into()),
    }));
    store
}

/// The same; the person asks to go back.
fn going_back() -> Store {
    acted(with_versions(), &[StoreAction::Rollback("media".into())])
}

fn screens() -> Vec<(&'static str, Store)> {
    let ready = || with_long_texts(ready_store());
    let at = |area| acted(ready(), &[StoreAction::Area(area)]);
    let search = |q: &str| acted(ready(), &[StoreAction::Search(q.into())]);
    let failed = StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(StoreError::Backend(BackendError::DiskFull)),
    };
    let remove = StoreAction::Remove("coder".into());
    vec![
        ("loading", loading_store()),
        ("error", error_store()),
        ("offline", offline_store()),
        ("no space", no_space_store()),
        ("no space, the launcher is asked", no_space_just_now()),
        ("no space, with numbers", no_space_numbers()),
        ("discover", at(Area::Discover)),
        ("categories", at(Area::Categories)),
        ("installed", at(Area::Installed)),
        ("updates", at(Area::Updates)),
        ("from a file", at(Area::InstallFile)),
        ("offline sources", at(Area::OfflineSources)),
        ("account", at(Area::Account)),
        ("search", search("coder")),
        ("search, nothing", search("nothing-matches-this")),
        ("an app", acted(ready(), &[open("media")])),
        ("an installed app", acted(ready(), &[open("coder")])),
        ("a foreign app", acted(ready(), &[open("firefox")])),
        ("prepares", installing(vec![])),
        ("no number", installing(vec![percent(None)])),
        ("loads", installing(vec![percent(Some(0.15))])),
        ("failed", installing(vec![failed])),
        (
            "another waits",
            acted(installing(vec![]), &[open("km-office")]),
        ),
        ("remove?", acted(ready(), &[open("coder"), remove])),
        ("go back?", going_back()),
    ]
}

/// Controls that stick out of the window (beyond half a point), or of the open question; in a
/// question all of them are visible at once.
fn outside(scene: &mut Scene, size: Size) -> Vec<String> {
    let tree = scene.ui.a11y_tree();
    let modal = |n: &&A11yNode| matches!(n.role, Role::Dialog | Role::AlertDialog);
    let dialog = tree.iter().find(modal).map(|n| n.rect);
    let (left, right) = dialog.map_or((0.0, size.w), |d| (d.x, d.right()));
    let bottom = dialog.map_or(f32::INFINITY, |d| d.bottom().min(size.h));
    let sticks_out = |r: &Rect| {
        let across = r.x < left - 0.5 || r.right() > right + 0.5;
        across || r.bottom() > bottom + 0.5
    };
    tree.iter()
        .filter(|n| n.focusable && sticks_out(&n.rect))
        .map(|n| format!("{:?} at {:?}, room {left}..{right}", n.name, n.rect))
        .collect()
}

#[test]
fn nothing_is_cut_off_and_every_control_is_in_reach() {
    let mut problems = Vec::new();
    for lang in LANGS {
        for size in SIZES {
            for (what, store) in screens() {
                let mut scene = Scene::new(store, lang, ThemeKind::Dark, size);
                let (_, drawn) = audit::record(|| scene.render());
                assert!(!drawn.texts.is_empty(), "{what}: nothing drawn");
                let found = audit::problems(&drawn).into_iter().map(|p| p.to_string());
                let place = format!("{what} ({lang:?}, {})", size.w);
                problems.extend(found.map(|p| format!("{place}: {p}")));
                let lost = outside(&mut scene, size);
                problems.extend(lost.into_iter().map(|p| format!("{place}: {p}")));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn a_button_says_that_it_prepares_until_the_first_part_begins() {
    for (lang, want) in [
        (Lang::De, "Wird vorbereitet…"),
        (Lang::En, "Preparing…"),
        (Lang::Ar, "جارٍ التحضير…"),
    ] {
        let store = installing(vec![]);
        let mut scene = Scene::new(store, lang, ThemeKind::Dark, WIDE);
        let texts = scene.a11y_texts().join("\n");
        assert!(texts.contains(want), "{lang:?}: {texts}");
        let store_loads = scene.ui.translator().t("store.state.loading").into_owned();
        assert!(!texts.contains(&store_loads), "{lang:?}: {texts}");
    }
}

/// VM, 25.12.2026: the way back was as wide as the page, its arrow in the middle, and the titles
/// "Permissions in plain words" and "Versions" touched the edge of their cards.
#[test]
fn the_way_back_begins_the_line_and_a_title_stands_above_its_rows() {
    for lang in LANGS {
        let mut scene = Scene::new(with_versions(), lang, ThemeKind::Dark, WIDE);
        let tr = |l: Label, scene: &Scene| l.resolve(scene.ui.translator()).into_owned();
        let back = tr(Label::key("store.aria.back"), &scene);
        let title = tr(Label::key("store.versions"), &scene);
        let version = Label::key_with("store.versions.version", &[("version", "1.4.2")]);
        let row = tr(version, &scene);
        let tree = scene.ui.a11y_tree();
        let named = |n: &&A11yNode| n.name.clone().map(|l| tr(l, &scene)).as_ref() == Some(&back);
        let button = tree.iter().find(named).expect("the way back").rect;
        assert!(button.w < 64.0, "{lang:?}: {button:?}");
        let (_, drawn) = audit::record(|| scene.render());
        let start = |text: &str| {
            let found = drawn.texts.iter().find(|t| t.text == text);
            let line = found.expect(text).lines[0];
            match lang {
                Lang::Ar => line.right(),
                _ => line.x,
            }
        };
        let (title, row) = (start(&title), start(&row));
        assert!(
            (title - row).abs() < 1.0,
            "{lang:?}: title at {title}, rows at {row}"
        );
    }
}

/// VM, 25.12.2026: "Discover" stood above every page, also above the installed apps.
#[test]
fn every_page_says_its_own_name() {
    let areas = [
        (Area::Discover, "store.area.discover"),
        (Area::Installed, "store.area.installed"),
        (Area::Updates, "store.area.updates"),
        (Area::InstallFile, "store.area.install-file"),
        (Area::OfflineSources, "store.area.offline-sources"),
        (Area::Account, "store.area.account"),
    ];
    for lang in LANGS {
        for (area, key) in areas {
            let store = acted(ready_store(), &[StoreAction::Area(area)]);
            let mut scene = Scene::new(store, lang, ThemeKind::Dark, WIDE);
            let name = scene.ui.translator().t(key).into_owned();
            let (_, drawn) = audit::record(|| scene.render());
            let times = drawn.texts.iter().filter(|t| t.text == name).count();
            // in the list of the pages, and above this one
            assert_eq!(times, 2, "{name} ({lang:?})");
        }
    }
}
