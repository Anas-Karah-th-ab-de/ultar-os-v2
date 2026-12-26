//! The page of an app that is neither in the catalogue nor installed (`store://app/<id>` of an app
//! that is gone; G1, 26.12.2026: the page had its id and nothing else): why there is nothing to
//! see, and what the person can do – try again when the store server did not answer, look
//! elsewhere when it did.

mod common;

use common::{Scene, COMPACT, LANGS, WIDE};
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::state::{Area, Store, Surface};
use ultar_ui::widgets::Label;

const APP: &str = "km-code-craft.codewerk";

/// The page the link leads to; `reached`: the store server answered.
fn page(reached: bool) -> Store {
    let mut s = Store::new();
    let link = ultar_store::deeplink::parse(&format!("store://app/{APP}")).unwrap();
    for action in link.actions() {
        assert!(s.act(action).is_empty());
    }
    s.event(StoreEvent::Reached(reached));
    let loaded = common::loaded_from_asset();
    assert!(loaded.catalog.app(APP).is_none(), "not in the fixture");
    s.event(StoreEvent::CatalogLoaded(Ok(loaded)));
    s.event(StoreEvent::Installed(Vec::new()));
    s
}

/// The read-out texts without the marks around their values.
fn texts(scene: &mut Scene) -> Vec<String> {
    let plain = |t: String| t.replace(['\u{2068}', '\u{2069}'], "");
    scene.a11y_texts().into_iter().map(plain).collect()
}

fn says(scene: &mut Scene, key: &str, args: &[(&str, &str)]) -> bool {
    let want = Label::key_with(key, args);
    let want = want.resolve(scene.ui.translator()).into_owned();
    let want = want.replace(['\u{2068}', '\u{2069}'], "");
    texts(scene).iter().any(|t| t.contains(&want))
}

#[test]
fn the_page_says_why_there_is_nothing_and_what_to_do() {
    let discover = StoreAction::Area(Area::Discover);
    for lang in LANGS {
        for size in [WIDE, COMPACT] {
            for (reached, why, other, first) in [
                (true, "not-listed", "unreached", discover.clone()),
                (false, "unreached", "not-listed", StoreAction::Retry),
            ] {
                let mut s = Scene::new(page(reached), lang, common::dark(), size);
                let at = format!("{lang:?} {size:?} {reached}");
                let title = [("name", "Codewerk")];
                assert!(says(&mut s, "store.unknown.title", &title), "{at}");
                assert!(says(&mut s, &format!("store.unknown.{why}"), &[]), "{at}");
                assert!(
                    !says(&mut s, &format!("store.unknown.{other}"), &[]),
                    "{at}"
                );
                assert!(texts(&mut s).iter().any(|t| t.contains(APP)), "{at}");
                for action in [first, StoreAction::Offline, StoreAction::Back] {
                    assert!(s.hits.node_for(&action).is_some(), "{at}: {action:?}");
                }
                assert!(s.hits.node_for(&StoreAction::Install(APP.into())).is_none());
            }
        }
    }
}

#[test]
fn trying_again_is_seen_at_once_and_an_app_that_came_has_its_page() {
    let mut s = Scene::new(page(false), LANGS[1], common::dark(), WIDE);
    assert_eq!(s.click(&StoreAction::Retry), [Command::ReloadCatalog]);
    assert_eq!(s.store.surface, Surface::Loading);
    s.rebuild();
    assert!(says(&mut s, "store.state.loading", &[]));
    // the server answers, and its catalogue has the app
    let mut loaded = common::loaded_from_asset();
    loaded.catalog.apps[0].id = APP.into();
    s.answer(StoreEvent::Reached(true));
    s.answer(StoreEvent::CatalogLoaded(Ok(loaded)));
    assert!(s.hits.node_for(&StoreAction::Install(APP.into())).is_some());
    assert!(!says(
        &mut s,
        "store.unknown.title",
        &[("name", "Codewerk")]
    ));
}

#[test]
fn trying_again_does_not_hide_an_installation_that_runs() {
    let mut s = page(false);
    s.act(StoreAction::Install("media".into()));
    assert!(s.busy());
    assert_eq!(s.act(StoreAction::Retry), [Command::ReloadCatalog]);
    assert_eq!(s.surface, Surface::Ready);
}
