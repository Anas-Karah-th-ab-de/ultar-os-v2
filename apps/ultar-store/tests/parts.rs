//! The percent of an installation runs twice – once while the package is loaded, once
//! while the system checks and unpacks it – and names the part that runs, on the app
//! page, on the tile and in a list row, in every language. The Store's own loaded package
//! files are a line of their own in "not enough space".

mod common;

use common::{no_space_store, Scene};
use ultar_store::action::{StoreAction, StoreEvent};
use ultar_store::component::OpPhase;
use ultar_store::error::{BackendError, StoreError};
use ultar_store::state::{Area, FreeEntry, InstalledApp, OpState};
use ultar_ui::Lang;

/// The two labels per language, as they read at 37 percent.
const LABELS: [(Lang, &str, &str); 3] = [
    (Lang::En, "Downloading… 37%", "Installing… 37%"),
    (Lang::Ar, "جارٍ التنزيل… 37٪", "جارٍ التثبيت… 37٪"),
    (Lang::De, "Wird geladen… 37 %", "Wird installiert… 37 %"),
];

fn part(phase: OpPhase) -> StoreEvent {
    StoreEvent::Phase {
        app: "media".into(),
        phase,
    }
}

fn percent(share: f32) -> StoreEvent {
    StoreEvent::Progress {
        app: "media".into(),
        percent: Some(share),
    }
}

fn shows(s: &mut Scene, text: &str) -> bool {
    s.a11y_texts().iter().any(|t| t.contains(text))
}

/// Runs both parts of an installation of `media` in the scene and checks the label of each.
fn both_parts_are_named(s: &mut Scene, loading: &str, installing: &str, place: &str) {
    s.store.act(StoreAction::Install("media".into()));
    let _ = s.answer(part(OpPhase::Download));
    let _ = s.answer(percent(0.37));
    assert!(shows(s, loading), "{loading} {place}: {:?}", s.a11y_texts());
    assert!(!shows(s, installing), "{place}");
    // the launcher's part names itself: the download's number is gone until its own comes
    let _ = s.answer(part(OpPhase::Unpack));
    let state = s.store.operation.as_ref().and_then(|o| o.state("media"));
    assert_eq!(state, Some(&OpState::Running(None)));
    assert!(!shows(s, loading) && !shows(s, installing), "{place}");
    let _ = s.answer(percent(0.37));
    assert!(shows(s, installing), "{installing} {place}");
    assert!(!shows(s, loading), "{place}");
}

#[test]
fn the_app_page_names_the_running_part_in_every_language() {
    for (lang, loading, installing) in LABELS {
        let mut s = Scene::ready(lang, common::dark(), true);
        s.store.act(StoreAction::Open("media".into()));
        both_parts_are_named(&mut s, loading, installing, "on the app page");
    }
}

#[test]
fn the_tile_names_the_running_part_in_every_language() {
    for (lang, loading, installing) in LABELS {
        let mut s = Scene::ready(lang, common::dark(), true);
        assert_eq!(s.store.area, Area::Discover);
        both_parts_are_named(&mut s, loading, installing, "on the tile");
    }
}

#[test]
fn the_list_row_names_the_running_part_on_the_desktop_and_the_phone() {
    for wide in [true, false] {
        for (lang, loading, installing) in LABELS {
            let mut s = Scene::ready(lang, common::dark(), wide);
            s.store.act(StoreAction::Search("media".into()));
            assert_eq!(s.store.area, Area::Search);
            both_parts_are_named(&mut s, loading, installing, "in the row");
        }
    }
}

#[test]
fn a_part_that_did_not_name_itself_shows_the_bare_number() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Open("media".into()));
    s.store.act(StoreAction::Install("media".into()));
    let _ = s.answer(percent(0.37));
    assert!(shows(&mut s, "37%"));
    assert!(!shows(&mut s, "Downloading…") && !shows(&mut s, "Installing… 37%"));
}

#[test]
fn a_new_installation_starts_without_the_part_of_the_one_before() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Install("media".into()));
    let _ = s.answer(part(OpPhase::Unpack));
    let _ = s.answer(StoreEvent::OperationDone {
        app: "media".into(),
        result: Ok(()),
    });
    assert!(s.store.operation.is_none());
    s.store.act(StoreAction::Install("media".into()));
    assert_eq!(s.store.operation.as_ref().and_then(|o| o.phase), None);
    // a part named after a cancel names nothing
    let _ = s.store.act(StoreAction::Cancel);
    let _ = s.answer(part(OpPhase::Download));
    assert!(s.store.operation.is_none());
}

#[test]
fn the_stores_own_packages_are_a_line_of_the_free_list_in_every_language() {
    let lines = [
        (Lang::En, "Package files the Store downloaded"),
        (Lang::Ar, "ملفات الحزم التي نزّلها المتجر"),
        (Lang::De, "Geladene Paketdateien des Stores"),
    ];
    for (lang, text) in lines {
        let mut s = Scene::new(no_space_store(), lang, common::dark(), common::WIDE);
        let own = FreeEntry {
            id: ultar_store::pkgcache::ENTRY_ID.into(),
            size: Some(45_000_000),
            selected: true,
        };
        let _ = s.answer(StoreEvent::FreeItems(vec![own], None, Some(100_000)));
        assert!(shows(&mut s, text), "{lang:?}: {:?}", s.a11y_texts());
        // it is chosen like every line and named when the person frees
        let cmds = s.click(&StoreAction::FreeGo);
        let free = ultar_store::action::Command::Free {
            ids: vec!["store-packages".into()],
            resume: Some("media".into()),
        };
        assert_eq!(cmds, [free]);
    }
}

/// The board's four cards in a row need the board's width: in the window a 1280-point screen opens
/// (some 770 points) four left "…" of every name.
#[test]
fn a_card_keeps_room_for_the_name_in_a_narrower_window() {
    let open = |s: &Scene| -> Vec<ultar_ui::Rect> {
        let nodes = s.hits.nodes_for_id("store.open");
        nodes.iter().filter_map(|n| s.ui.rect(*n)).collect()
    };
    for (width, in_a_row) in [(1280.0, 4), (1000.0, 3), (770.0, 2)] {
        let size = ultar_ui::Size::new(width, 700.0);
        let s = Scene::new(common::ready_store(), Lang::En, common::dark(), size);
        let cards = open(&s);
        let first = cards.first().expect("cards");
        let row = cards.iter().filter(|r| (r.y - first.y).abs() < 1.0);
        assert_eq!(row.count(), in_a_row, "{width}");
        assert!(first.w >= 190.0, "{width}: {}", first.w);
    }
}

/// An update started on the updates page that the launcher refuses is said there, not only on the
/// app's own page.
#[test]
fn a_refused_update_is_said_on_the_updates_page() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    let mut offered = common::loaded_from_asset();
    let media = offered.catalog.apps.iter_mut().find(|a| a.id == "media");
    media.expect("media").version = Some("1.1.0".into());
    let _ = s.answer(StoreEvent::CatalogLoaded(Ok(offered)));
    let _ = s.answer(StoreEvent::Installed(vec![InstalledApp {
        id: "media".into(),
        version: "1.0.0".into(),
        size: None,
        last_used_ms: None,
    }]));
    s.store.act(StoreAction::Area(Area::Updates));
    s.rebuild();
    assert!(!shows(&mut s, "The package was refused"));
    let _ = s.click(&StoreAction::Install("media".into()));
    let _ = s.answer(StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(StoreError::from(BackendError::PackageRefused)),
    });
    assert_eq!(s.store.area, Area::Updates);
    assert!(
        shows(&mut s, "The package was refused"),
        "{:?}",
        s.a11y_texts()
    );
}
