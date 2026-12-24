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
use ultar_ui::ui::NodeId;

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

/// The areas the sidebar marks, and whether their marks can be seen.
fn marked(app: &mut App) -> Vec<(&'static str, bool)> {
    let entries = app.view.shell.entries().iter();
    let items: Vec<(NodeId, usize)> = entries
        .filter_map(|(node, act)| match act {
            Act::Area(area) => Some((*node, *area)),
            _ => None,
        })
        .collect();
    let height = app.ui.size().h;
    let tree = app.ui.a11y_tree();
    let mut all = Vec::new();
    for (node, area) in items {
        let Some(item) = tree.iter().find(|n| n.id == node && n.part.is_none()) else {
            continue;
        };
        if item.state.selected == Some(true) {
            let seen = item.rect.y >= 0.0 && item.rect.y + item.rect.h <= height;
            all.push((AREAS[area].id, seen));
        }
    }
    all
}

/// Found at the device (G1, package 9018): a page opened by its address while Settings ran (the
/// bar, the helper) was shown, and the sidebar went on marking the page before it. The same
/// held for a link of a page (Wi-Fi without an adapter: to the cable).
#[test]
fn a_page_opened_from_elsewhere_is_the_marked_one_of_the_sidebar() {
    let world = board_world(3, true);
    for lang in [Lang::De, Lang::Ar, Lang::En] {
        let size = content_size(1180.0, 700.0);
        let mut app = app(&world, lang, ThemeKind::Dark, size, "displays");
        assert_eq!(marked(&mut app), [("displays", true)], "{lang:?}");
        // by its address: near, below the fold, with a page below the area
        for (uri, area) in [
            ("settings://wifi", "wifi"),
            ("settings://about", "about"),
            ("settings://sharing/developer", "sharing"),
        ] {
            app.open_address(Some(uri)).unwrap();
            assert_eq!(marked(&mut app), [(area, true)], "{lang:?} {uri}");
        }
        // an address without a page changes nothing
        app.open_address(Some("settings://nowhere")).unwrap();
        assert_eq!(marked(&mut app), [("sharing", true)], "{lang:?}");
        // a search typed before gives way: the sidebar lists every area again
        let field = app.view.search.expect("search");
        click(&mut app, field);
        type_text(&mut app, "zzz");
        assert!(marked(&mut app).is_empty(), "{lang:?}: nothing found");
        app.open_address(Some("settings://sound")).unwrap();
        assert_eq!(marked(&mut app), [("sound", true)], "{lang:?}");
        let field = app.view.search.expect("search");
        assert_eq!(app.ui.text(field).ok(), Some(""), "{lang:?}");
        // a click in the sidebar marks as before, and once
        let item = app.view.node(Act::Area(index_of("home").unwrap())).unwrap();
        click(&mut app, item);
        assert_eq!(marked(&mut app), [("home", true)], "{lang:?}");
    }
}

/// The link of a page to another area marks that area too.
#[test]
fn a_link_of_a_page_marks_the_area_it_leads_to() {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        let net = w.net.as_mut().expect("network");
        net.wifi_present = false;
        net.wifi_link = None;
        net.networks_supported = false;
    }
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::De, ThemeKind::Dark, size, "wifi");
    activate(&mut app, Act::WifiWired);
    assert_eq!(app.state.area, index_of("network").unwrap());
    assert_eq!(marked(&mut app), [("network", true)]);
}
