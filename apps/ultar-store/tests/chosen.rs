//! Components chosen at the installation (`apps.install_selection`, written by
//! `ultar-firstboot`): the Discover page names how many are still missing and their cards
//! carry the "Chosen" badge and a button to the page that installs them; one this source has no
//! package of says that instead (G1, 26.12.2026: a mark that promised what no button did).
//! Installed ones and unknown ids are not shown.

mod common;

use common::{Scene, COMPACT, LANGS, WIDE};
use ultar_store::action::{StoreAction, StoreEvent};
use ultar_store::settings::{AppUpdateSettings, CHOSEN, MAX_CHOSEN};
use ultar_store::state::{Area, Store};
use ultar_ui::Lang;

/// Whether a read-out text contains `want` (the bidi isolates around arguments removed).
fn has(scene: &mut Scene, want: &str) -> bool {
    scene
        .a11y_texts()
        .iter()
        .any(|t| t.replace(['\u{2068}', '\u{2069}'], "").contains(want))
}

#[test]
fn missing_chosen_components_are_named_and_marked() {
    for wide in [true, false] {
        let mut s = Scene::ready(LANGS[1], common::dark(), wide);
        let installed: Vec<String> = s.store.installed.iter().map(|a| a.id.clone()).collect();
        let missing: Vec<String> = s
            .store
            .apps()
            .iter()
            .map(|a| a.id.clone())
            .filter(|id| !installed.contains(id))
            .take(2)
            .collect();
        assert_eq!(missing.len(), 2, "the fixture has apps not installed");
        s.rebuild();
        assert!(
            !has(&mut s, "chosen at installation"),
            "nothing chosen: no hint"
        );
        let mut chosen = missing.clone();
        chosen.extend(installed.first().cloned());
        chosen.push("not-in-the-catalogue".into());
        s.store.chosen = chosen;
        assert_eq!(s.store.chosen_missing().len(), 2);
        s.rebuild();
        assert!(has(&mut s, "2 components chosen at installation"));
        if wide {
            // The compact row is read out by its name (the badge is inside it).
            assert!(has(&mut s, "Chosen, "), "{:?}", s.a11y_texts());
        }
    }
}

/// Media can be installed from here, of Mesh this source has no package; both were chosen.
fn half() -> Store {
    let mut loaded = common::loaded_from_asset();
    for app in &mut loaded.catalog.apps {
        app.size_installed = (app.id == "communication").then_some(40 << 20);
        if app.id == "mesh" {
            app.pin.package = None;
        }
    }
    let mut store = Store::new();
    store.event(StoreEvent::CatalogLoaded(Ok(loaded)));
    store.chosen = vec!["media".into(), "mesh".into()];
    store
}

#[test]
fn a_chosen_one_has_a_button_and_one_without_a_package_says_so() {
    let mut s = Scene::new(half(), Lang::En, common::dark(), WIDE);
    assert_eq!(s.store.chosen_missing().len(), 1);
    assert_eq!(s.store.chosen_absent().len(), 1);
    assert!(has(
        &mut s,
        "One component chosen at installation is not installed yet"
    ));
    assert!(has(&mut s, "No package in this source yet: Mesh."));
    // the card of Media: its head and its button lead to its page, and that one installs it
    let ways = |s: &Scene, id: &str| {
        let open = StoreAction::Open(id.into());
        let all = s.hits.nodes_for_id("store.open").into_iter();
        all.filter(|n| s.hits.action_of(*n) == Some(&open)).count()
    };
    assert_eq!((ways(&s, "media"), ways(&s, "mesh")), (2, 1));
    let open = StoreAction::Open("media".into());
    let button = s.hits.nodes_for_id("store.open").into_iter().rfind(|n| {
        let there = s.hits.action_of(*n) == Some(&open);
        there && s.ui.rect(*n).is_some_and(|r| r.w < 160.0)
    });
    s.click_node(button.expect("a button on the card"));
    assert_eq!(s.store.area, Area::AppPage);
    s.rebuild();
    let install = StoreAction::Install("media".into());
    assert!(s.hits.node_for(&install).is_some());
    // the page of the other says the same as its card
    let mut store = half();
    store.act(StoreAction::Open("mesh".into()));
    let mut s = Scene::new(store, Lang::En, common::dark(), WIDE);
    assert!(has(&mut s, "Not available from this source yet."));
}

#[test]
fn when_none_of_them_can_be_installed_the_hint_promises_nothing() {
    for size in [WIDE, COMPACT] {
        let mut store = half();
        store.chosen = vec!["mesh".into()];
        let mut s = Scene::new(store, Lang::En, common::dark(), size);
        assert!(has(&mut s, "There is no package here yet"), "{size:?}");
        assert!(has(&mut s, "Mesh: cannot be installed"), "{size:?}");
        assert!(!has(&mut s, "to install it"), "{size:?}");
        assert!(!has(&mut s, "Chosen, "), "{size:?}");
    }
}

#[test]
fn a_card_names_what_the_app_takes_where_the_catalogue_says_it() {
    let mut s = Scene::new(half(), Lang::En, common::dark(), WIDE);
    assert!(has(&mut s, "40.0 MB"), "{:?}", s.a11y_texts());
    // … and has the dash where it does not
    assert!(has(&mut s, "—, "), "{:?}", s.a11y_texts());
}

#[test]
fn the_setting_is_taken_only_when_valid() {
    let mut settings = AppUpdateSettings::default();
    let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(settings.set_list(CHOSEN, &list(&["km-office", "coder"])));
    assert_eq!(settings.chosen, ["km-office", "coder"]);
    assert!(!settings.set_list(CHOSEN, &list(&["Bad Id"])));
    assert!(!settings.set_list("apps.autostart", &list(&["coder"])));
    let many: Vec<String> = (0..=MAX_CHOSEN).map(|i| format!("a{i}")).collect();
    assert!(!settings.set_list(CHOSEN, &many));
    assert_eq!(
        settings.chosen,
        ["km-office", "coder"],
        "the last good value stays"
    );
}
