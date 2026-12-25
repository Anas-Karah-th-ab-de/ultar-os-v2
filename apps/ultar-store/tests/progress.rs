//! Download progress in percent, the size of installed apps and the way to Settings ›
//! Storage after a download that ran out of space (OFFEN-PLAN 2.6): model and view.

mod common;

use common::{ready_store, Scene};
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::error::{BackendError, SourceError, StoreError};
use ultar_store::state::{Area, InstalledSize, OpState, Store};
use ultar_store::view::Page;
use ultar_ui::Lang;

fn progress(app: &str, percent: Option<f32>) -> StoreEvent {
    StoreEvent::Progress {
        app: app.into(),
        percent,
    }
}

fn failed(app: &str, error: StoreError) -> StoreEvent {
    StoreEvent::OperationDone {
        app: app.into(),
        result: Err(error),
    }
}

/// The app page of `media` with a running installation.
fn installing() -> Scene {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Open("media".into()));
    s.store.act(StoreAction::Install("media".into()));
    s.rebuild();
    s
}

fn state_of<'a>(store: &'a Store, app: &str) -> Option<&'a OpState> {
    store.operation.as_ref().and_then(|o| o.state(app))
}

#[test]
fn the_percent_follows_the_download_and_is_taken_back_for_the_system_part() {
    let mut s = installing();
    assert_eq!(state_of(&s.store, "media"), Some(&OpState::Running(None)));
    let _ = s.answer(progress("media", Some(0.37)));
    assert_eq!(
        state_of(&s.store, "media"),
        Some(&OpState::Running(Some(0.37)))
    );
    assert!(s.a11y_texts().iter().any(|t| t.contains("37%")));
    // The download is done; the launcher's part has no number.
    let _ = s.answer(progress("media", None));
    assert_eq!(state_of(&s.store, "media"), Some(&OpState::Running(None)));
    assert!(!s.a11y_texts().iter().any(|t| t.contains('%')));
}

/// The percent comes many times a second, each time with a new page: "Cancel" is a click all the
/// same, and a menu that was opened stays open.
#[test]
fn the_page_waits_with_the_percent_while_something_is_held() {
    use ultar_ui::event::{Event, PointerButton};
    let button = PointerButton::Primary;
    for wide in [true, false] {
        let mut s = installing();
        s.ui = Scene::ready(Lang::En, common::dark(), wide).ui;
        let mut page = Page::default();
        page.outdated();
        page.show(&mut s.ui, &s.store).unwrap();
        s.ui.layout();
        let cancel = page.hits.node_for(&StoreAction::Cancel).unwrap();
        s.ui.scroll_into_view(cancel).unwrap();
        s.ui.layout();
        let pos = s.ui.rect(cancel).unwrap().center();
        s.ui.handle(Event::PointerDown { pos, button });
        for percent in [0.2, 0.4] {
            let _ = s.store.event(progress("media", Some(percent)));
            page.outdated();
            page.show(&mut s.ui, &s.store).unwrap();
        }
        let actions = s.ui.handle(Event::PointerUp { pos, button }).actions;
        let mut said = actions.iter().filter_map(|a| page.hits.translate(&s.ui, a));
        assert_eq!(said.next(), Some(StoreAction::Cancel), "wide: {wide}");
        page.show(&mut s.ui, &s.store).unwrap();
        assert!(s.a11y_texts().iter().any(|t| t.contains("40%")));
        let Some(more) = page.hits.node_for(&StoreAction::More) else {
            assert!(wide);
            continue;
        };
        page.hits.open_more(&mut s.ui, more).unwrap();
        page.outdated();
        page.show(&mut s.ui, &s.store).unwrap();
        assert_eq!(s.ui.menu_owner(), Some(more));
    }
}

#[test]
fn progress_of_another_app_or_after_a_cancel_changes_nothing() {
    let mut s = installing();
    let _ = s.answer(progress("coder", Some(0.5)));
    assert_eq!(state_of(&s.store, "media"), Some(&OpState::Running(None)));
    assert_eq!(state_of(&s.store, "coder"), None);
    let cmds = s.click(&StoreAction::Cancel);
    assert!(matches!(cmds.as_slice(), [Command::CancelOp { .. }]));
    // A block that was still on its way when the person cancelled.
    let _ = s.answer(progress("media", Some(0.9)));
    assert!(s.store.operation.is_none());
    assert!(s.store.last_error.is_none());
    assert!(!s.a11y_texts().iter().any(|t| t.contains("90%")));
    assert!(s
        .hits
        .node_for(&StoreAction::Install("media".into()))
        .is_some());
}

#[test]
fn a_failed_download_ends_the_percent_and_offers_install_again() {
    let mut s = installing();
    let _ = s.answer(progress("media", Some(0.6)));
    let _ = s.answer(failed("media", SourceError::PackageMismatch.into()));
    assert_eq!(state_of(&s.store, "media"), Some(&OpState::Failed));
    assert!(!s.a11y_texts().iter().any(|t| t.contains("60%")));
    assert!(s
        .hits
        .node_for(&StoreAction::Install("media".into()))
        .is_some());
    // Not a space problem: no way to the storage settings is offered.
    assert!(s.hits.node_for(&StoreAction::OpenStorage).is_none());
}

#[test]
fn the_tile_shows_the_percent_while_its_app_is_loaded() {
    let mut s = Scene::ready(Lang::En, common::dark(), true);
    s.store.act(StoreAction::Install("media".into()));
    s.rebuild();
    assert_eq!(s.store.area, Area::Discover);
    assert!(s.a11y_texts().iter().any(|t| t.contains("Installing…")));
    let _ = s.answer(progress("media", Some(0.42)));
    assert!(s.a11y_texts().iter().any(|t| t.contains("42%")));
    assert!(!s.a11y_texts().iter().any(|t| t.contains("Installing…")));
    let _ = s.answer(StoreEvent::OperationDone {
        app: "media".into(),
        result: Ok(()),
    });
    let texts = s.a11y_texts();
    assert!(!texts
        .iter()
        .any(|t| t.contains("42%") || t.contains("Installing…")));
}

#[test]
fn a_full_disk_names_the_reason_and_leads_to_the_storage_settings() {
    let mut s = installing();
    let _ = s.answer(failed("media", BackendError::DiskFull.into()));
    assert_eq!(state_of(&s.store, "media"), Some(&OpState::Failed));
    let texts = s.a11y_texts();
    assert!(
        texts.iter().any(|t| t.contains("ran full")),
        "reason missing: {texts:?}"
    );
    let cmds = s.click(&StoreAction::OpenStorage);
    assert_eq!(cmds, vec![Command::OpenStorage]);
    // The Store frees nothing itself and the installation can be tried again.
    assert!(s
        .hits
        .node_for(&StoreAction::Install("media".into()))
        .is_some());
}

/// `ready_store` with a catalogue figure for the installed Coder (1.0.0).
fn sized_store(catalogue_version: &str) -> Store {
    let mut s = ready_store();
    let data = s.catalog.data.as_mut().expect("catalogue");
    let coder = data
        .apps
        .iter_mut()
        .find(|a| a.id == "coder")
        .expect("coder");
    coder.version = Some(catalogue_version.into());
    coder.size_installed = Some(50 * 1024 * 1024);
    s
}

#[test]
fn installed_size_is_measured_or_the_catalogue_figure_of_the_same_version() {
    let mut s = sized_store("1.0.0");
    assert_eq!(
        s.installed_size("coder"),
        Some(InstalledSize::Catalogue(50 * 1024 * 1024))
    );
    // The catalogue names no size for it.
    assert_eq!(s.installed_size("assistant"), None);
    // Not installed at all.
    assert_eq!(s.installed_size("media"), None);
    // A number of the launcher wins.
    s.installed
        .iter_mut()
        .find(|a| a.id == "coder")
        .expect("installed")
        .size = Some(7);
    assert_eq!(s.installed_size("coder"), Some(InstalledSize::Measured(7)));
    // The catalogue describes another version: its size would be a guess.
    assert_eq!(sized_store("2.0.0").installed_size("coder"), None);
}

#[test]
fn the_installed_list_names_where_a_size_comes_from() {
    let mut store = sized_store("1.0.0");
    store.act(StoreAction::Area(Area::Installed));
    let mut s = Scene::new(store, Lang::En, common::dark(), common::WIDE);
    let texts = s.a11y_texts();
    assert!(
        texts
            .iter()
            .any(|t| t.contains("50") && t.contains("catalogue figure")),
        "catalogue size missing: {texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.contains("Assistant") && t.contains('—') && !t.contains("catalogue")),
        "an unknown size stays the dash: {texts:?}"
    );
}

/// What the launcher measured wins over the catalogue's figure and is worded as measured.
#[test]
fn a_measured_size_replaces_the_catalogue_figure_in_the_list() {
    let mut store = sized_store("1.0.0");
    let coder = store.installed.iter_mut().find(|a| a.id == "coder");
    coder.expect("installed").size = Some(3 * 1024 * 1024);
    store.act(StoreAction::Area(Area::Installed));
    let mut s = Scene::new(store, Lang::En, common::dark(), common::WIDE);
    let texts = s.a11y_texts();
    assert!(
        texts
            .iter()
            .any(|t| t.contains('3') && t.contains("measured, with your data")),
        "measured size missing: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("catalogue figure")),
        "the catalogue figure must not be shown beside a measured size: {texts:?}"
    );
}

#[test]
fn the_new_texts_exist_in_every_language() {
    for lang in Lang::ALL {
        let tr = ultar_store::i18n::translator(lang).expect("catalog");
        for key in [
            "store.badge.running",
            "store.installed.size.catalog",
            "store.installed.size.measured",
            "store.error.disk-full",
            "store.storage.open",
        ] {
            assert!(tr.catalog(lang).contains(key), "{key} missing in {lang:?}");
        }
    }
}
