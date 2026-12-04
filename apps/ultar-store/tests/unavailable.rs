//! Entries a catalogue names without a package (the image catalogue alone).

mod common;

use common::Scene;
use ultar_store::action::{StoreAction, StoreEvent};

/// The image catalogue alone (no store server, no stick) names the components but carries no
/// package: the app page says so and offers no Install button – no click that does nothing.
#[test]
fn an_entry_without_a_package_offers_no_install_button() {
    use ultar_store::source::{CatalogSource, EmbeddedCatalogSource};
    let image = EmbeddedCatalogSource::new("image", include_str!("fixtures/sample-catalog.toml"))
        .load()
        .unwrap();
    assert!(image.dir.is_none());
    for lang in common::LANGS {
        let mut store = ultar_store::state::Store::new();
        store.event(StoreEvent::CatalogLoaded(Ok(image.clone())));
        store.act(StoreAction::Open("media".into()));
        let mut s = Scene::new(store, lang, common::dark(), common::WIDE);
        assert_eq!(s.hits.node_for(&StoreAction::Install("media".into())), None);
        let tr = ultar_store::i18n::full_translator(lang).unwrap();
        let text = tr.t("store.app.unavailable").into_owned();
        assert!(
            s.a11y_texts().iter().any(|t| t.contains(&text)),
            "{lang:?}: the page does not say that the app is unavailable"
        );
        // and the "chosen at installation" hint does not ask for what cannot be delivered
        s.store.chosen = vec!["media".into()];
        assert!(s.store.chosen_missing().is_empty());
    }
    // the same entry from a source that carries packages keeps its Install button
    let mut store = ultar_store::state::Store::new();
    store.event(StoreEvent::CatalogLoaded(Ok(common::loaded_from_asset())));
    store.act(StoreAction::Open("media".into()));
    let s = Scene::new(store, common::LANGS[0], common::dark(), common::WIDE);
    assert!(s
        .hits
        .node_for(&StoreAction::Install("media".into()))
        .is_some());
}

/// The catalogue the image ships lists no app: Discover says where apps come from instead of
/// showing entries that cannot be installed (no card, no Install button), wide and compact.
#[test]
fn the_image_catalogue_alone_shows_where_apps_come_from() {
    use ultar_store::source::{CatalogSource, EmbeddedCatalogSource};
    let image = EmbeddedCatalogSource::new("image", ultar_store::BUILT_IN_CATALOG)
        .load()
        .unwrap();
    assert!(image.catalog.apps.is_empty());
    for lang in common::LANGS {
        for size in [common::WIDE, common::COMPACT] {
            let mut store = ultar_store::state::Store::new();
            store.event(StoreEvent::CatalogLoaded(Ok(image.clone())));
            let mut s = Scene::new(store, lang, common::dark(), size);
            let tr = ultar_store::i18n::full_translator(lang).unwrap();
            let texts = s.a11y_texts();
            for key in ["store.discover.empty", "store.discover.empty-hint"] {
                let want = tr.t(key).into_owned();
                assert!(
                    texts.iter().any(|t| t.contains(&want)),
                    "{lang:?} {size:?}: {key} is not shown"
                );
            }
        }
    }
}
