//! Entries a catalogue names without a package (the image catalogue alone).

mod common;

use common::Scene;
use ultar_store::action::{StoreAction, StoreEvent};

/// The image catalogue alone (no store server, no stick) names the components but carries no
/// package: the app page says so and offers no Install button – no click that does nothing.
#[test]
fn an_entry_without_a_package_offers_no_install_button() {
    use ultar_store::source::{CatalogSource, EmbeddedCatalogSource};
    let image = EmbeddedCatalogSource::new("image", ultar_store::BUILT_IN_CATALOG)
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
