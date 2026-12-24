//! Nothing is cut off (finding on a device, 24.12.2026: the question before removing an app ran
//! out of its dialog, a long description ended at the edge of the window, card texts ended
//! without "…"): every page, state and question of the Store in Arabic, English and German, in
//! a window and on a phone, with texts as long as a real catalogue has them. What is drawn is
//! audited (`ultar_ui::audit`), and every control lies inside the window and its dialog.

mod common;

use common::{
    error_store, loading_store, no_space_store, offline_store, ready_store, Scene, COMPACT, WIDE,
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
use ultar_ui::{Lang, Size};

const LANGS: [Lang; 3] = [Lang::Ar, Lang::En, Lang::De];
/// The board's window, a smaller one, a phone.
const SIZES: [Size; 3] = [WIDE, Size::new(960.0, 640.0), COMPACT];

fn long() -> Loc {
    let de = "Für Entwickler: prüft ultar-app.toml, packt das Programm mit seinen Dateien und \
              unterschreibt es mit Ihrem eigenen Schlüssel; danach liegt es im Ordner Ausgabe.";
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

/// `media` 1.4.2 is installed, 1.4.1 kept; the person asks to go back.
fn going_back() -> Store {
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
    acted(store, &[StoreAction::Rollback("media".into())])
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
        ("discover", at(Area::Discover)),
        ("categories", at(Area::Categories)),
        ("installed", at(Area::Installed)),
        ("updates", at(Area::Updates)),
        ("from a file", at(Area::InstallFile)),
        ("offline sources", at(Area::OfflineSources)),
        ("account", at(Area::Account)),
        ("search", search("coder")),
        ("search, nothing", search("nothing-matches-this")),
        ("search, long", search("nothing matches these many words of mine")),
        ("an app", acted(ready(), &[open("media")])),
        ("an installed app", acted(ready(), &[open("coder")])),
        ("a foreign app", acted(ready(), &[open("firefox")])),
        ("prepares", installing(vec![])),
        ("no number", installing(vec![percent(None)])),
        ("loads", installing(vec![percent(Some(0.15))])),
        ("failed", installing(vec![failed])),
        ("another waits", acted(installing(vec![]), &[open("km-office")])),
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
