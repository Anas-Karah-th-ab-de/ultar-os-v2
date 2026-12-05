//! Reference pictures of the Settings app (UI-UMBAU B5): every area the wide sidebar lists,
//! at the boards' wide size, and the compact list plus one compact page – each in Arabic and
//! English, dark and light. Stable names: `area-<id>`, `compact-list`, `compact-displays`
//! (`tests/snapshots/<name>-<lang>-<theme>.png`). `ULTAR_UPDATE_SNAPSHOTS=1` writes them.

mod common;

use common::*;
use std::path::PathBuf;
use ultar_i18n::Lang;
use ultar_settings::areas::AREAS;
use ultar_ui::snapshot::Snapshots;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

const VARIANTS: [(Lang, ThemeKind); 4] = [
    (Lang::Ar, ThemeKind::Dark),
    (Lang::Ar, ThemeKind::Light),
    (Lang::En, ThemeKind::Dark),
    (Lang::En, ThemeKind::Light),
];

/// The phone's size (boards *CompactSettings*).
const COMPACT: Size = Size::new(360.0, 712.0);

fn set() -> Snapshots {
    Snapshots::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"))
}

/// The app opened on `area` (the stored theme of the fake world is not applied: the picture
/// shows the variant asked for).
fn opened(
    world: &ultar_settings::service::fake::Shared,
    v: (Lang, ThemeKind),
    size: Size,
    area: &str,
) -> ultar_settings::App {
    app(world, v.0, v.1, size, area)
}

#[test]
fn every_area_matches_its_reference() {
    let set = set();
    let mut problems = Vec::new();
    for v in VARIANTS {
        let world = board_world(3, true);
        let listed = opened(&world, v, content_size(1440.0, 900.0), "displays")
            .view
            .nav_areas
            .clone();
        for index in listed {
            let id = AREAS[index].id;
            let mut app = opened(&world, v, content_size(1440.0, 900.0), id);
            if let Err(e) = set.assert_ui(&format!("area-{id}"), &mut app.ui) {
                problems.push(format!("{id} {v:?}: {e}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_compact_list_and_a_compact_page_match_their_references() {
    let set = set();
    let mut problems = Vec::new();
    for v in VARIANTS {
        let world = board_world(1, true);
        let mut list = opened(&world, v, COMPACT, "displays");
        list.state.compact_list = true;
        ultar_settings::view::build(&mut list.ui, &list.state, &mut list.view).expect("build");
        let mut page = opened(&world, v, COMPACT, "displays");
        for (name, app) in [("compact-list", &mut list), ("compact-displays", &mut page)] {
            if let Err(e) = set.assert_ui(name, &mut app.ui) {
                problems.push(format!("{name} {v:?}: {e}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The start page, the search, "What changed?" and the problem solver (UI plan L6), each
/// compact and wide: `home-`, `search-`, `history-`, `fix-wifi-` + `compact`/`wide`.
#[test]
fn the_start_page_search_history_and_solver_match_their_references() {
    use common::living::{living_world, online};
    let set = set();
    let mut problems = Vec::new();
    for v in VARIANTS {
        for (size_name, size) in [("compact", COMPACT), ("wide", content_size(1440.0, 900.0))] {
            let world = living_world();
            // the stored theme is the variant's: a click lets the window follow settingsd
            let word = if v.1 == ThemeKind::Light {
                "light"
            } else {
                "dark"
            };
            for item in world
                .borrow_mut()
                .panels
                .iter_mut()
                .flatten()
                .flat_map(|p| p.items.iter_mut())
            {
                if item.key == ultar_look::keys::THEME {
                    item.value = ultar_bus::messages::settings::SettingValue::Text(word.into());
                }
            }
            let mut pages = Vec::new();
            pages.push(("home", opened(&world, v, size, "home")));
            pages.push(("history", opened(&world, v, size, "history")));
            let mut search = opened(&world, v, size, "home");
            if size_name == "compact" {
                search.state.compact_list = true;
                ultar_settings::view::build(&mut search.ui, &search.state, &mut search.view)
                    .expect("build");
            }
            let field = search.view.search.expect("search");
            click(&mut search, field);
            let word = search
                .ui
                .translator()
                .t("app.settings.search.suggest.2")
                .into_owned();
            type_text(&mut search, &word);
            pages.push(("search", search));
            world.borrow_mut().net = Some(ultar_bus::messages::net::NetState {
                wifi_on: false,
                ssid: None,
                signal_percent: None,
                ..online()
            });
            let mut fix = opened(&world, v, size, "wifi");
            activate(&mut fix, ultar_settings::action::Act::Troubleshoot);
            pages.push(("fix-wifi", fix));
            for (name, mut app) in pages {
                let name = format!("{name}-{size_name}");
                if let Err(e) = set.assert_ui(&name, &mut app.ui) {
                    problems.push(format!("{name} {v:?}: {e}"));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
