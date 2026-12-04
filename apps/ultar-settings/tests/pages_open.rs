//! Every area opens from the sidebar (UI-UMBAU N10: at the device "Apps" and "Apps from other
//! systems" left the previous page standing): a click on the area replaces the content with
//! its page – also with an app list from the launcher and without the service for apps from
//! other systems.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, AREAS};
use ultar_settings::service::system::AppEntry;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

/// Every name of the screen-reader tree, translated.
fn names(app: &mut App) -> Vec<String> {
    let tr = app.ui.translator().clone();
    app.ui
        .a11y_tree()
        .iter()
        .filter_map(|n| n.name.as_ref())
        .map(|l| l.resolve(&tr).into_owned())
        .collect()
}

#[test]
fn every_area_opens_from_the_sidebar_after_search() {
    let world = board_world(3, true);
    world.borrow_mut().system.apps = Some(vec![AppEntry {
        id: "org.ultar.files".into(),
        version: "0.9.0".into(),
        permissions: vec![("network".into(), true)],
    }]);
    world.borrow_mut().system.foreign = None;
    for lang in [Lang::Ar, Lang::En] {
        for area in ["apps", "foreign"] {
            let size = content_size(1440.0, 900.0);
            let mut app = app(&world, lang, ThemeKind::Dark, size, "search");
            let index = index_of(area).unwrap();
            let item = app
                .view
                .node(Act::Area(index))
                .expect("area in the sidebar");
            app.ui.scroll_into_view(item).unwrap();
            click(&mut app, item);
            assert_eq!(AREAS[app.state.area].id, area, "{lang:?}");
            let title = app
                .ui
                .translator()
                .t(&AREAS[index].label_key())
                .into_owned();
            let shown = names(&mut app).iter().filter(|n| **n == title).count();
            assert!(shown >= 2, "{lang:?} {area}: no page title (sidebar only)");
        }
    }
}
