//! Settings on a TV box: the remote control alone (four arrows, OK, Back – `Ui::set_remote`,
//! which the window switches on when the launcher says `ULTAR_INPUT=remote`) reaches every
//! stop of every area. Before, the first Down stopped at the sidebar's scroll container and
//! a slider or the search field kept the arrows for itself.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, AREAS};
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::Widget;

/// More presses than the longest page takes (a text to read scrolls line by line).
const MOST: usize = 4000;

fn remote(world: &Shared, lang: Lang, area: &str) -> App {
    let size = content_size(1280.0, 720.0);
    let mut app = app(world, lang, ThemeKind::Dark, size, area);
    app.ui.set_remote(true);
    app
}

/// Presses `with` until `last` has the focus; the stops in the order they were reached.
fn walk(app: &mut App, with: Key, last: NodeId) -> Vec<NodeId> {
    let mut passed = Vec::new();
    for _ in 0..MOST {
        key(app, with);
        let Some(now) = app.ui.focused() else {
            continue;
        };
        if passed.last() != Some(&now) {
            passed.push(now);
        }
        if now == last {
            break;
        }
    }
    passed
}

fn is_scroll(app: &App, id: NodeId) -> bool {
    matches!(app.ui.widget(id), Some(Widget::Scroll(_)))
}

/// `true` when `id` lies somewhere under `above`.
fn under(app: &App, id: NodeId, above: NodeId) -> bool {
    let mut stack = app.ui.children(above).to_vec();
    while let Some(node) = stack.pop() {
        if node == id {
            return true;
        }
        stack.extend_from_slice(app.ui.children(node));
    }
    false
}

#[test]
fn every_stop_of_every_area_is_reached_with_down_and_again_with_up() {
    // an empty board in both directions, and a device in use (sound, network, users)
    let worlds: [(Lang, fn() -> Shared); 3] = [
        (Lang::De, || board_world(1, true)),
        (Lang::Ar, || board_world(1, true)),
        (Lang::De, living::living_world),
    ];
    for (lang, world) in worlds {
        for area in AREAS.iter() {
            let world = world();
            let mut app = remote(&world, lang, area.id);
            let order = app.ui.focus_order();
            let (first, last) = (order[0], order[order.len() - 1]);
            for scroll in order.iter().filter(|id| is_scroll(&app, **id)) {
                assert!(
                    !order.iter().any(|stop| under(&app, *stop, *scroll)),
                    "{} {lang:?}: a list with stops is no stop itself",
                    area.id
                );
            }
            let down = walk(&mut app, Key::ArrowDown, last);
            assert_eq!(down, order, "{} {lang:?}: Down passes every stop", area.id);
            assert_eq!(
                app.ui.focus_order(),
                order,
                "{}: passing changes nothing",
                area.id
            );
            assert_eq!(AREAS[app.state.area].id, area.id);
            let mut up = walk(&mut app, Key::ArrowUp, first);
            up.reverse();
            assert_eq!(up, order[..order.len() - 1], "{} {lang:?}: and Up", area.id);
        }
    }
}

#[test]
fn the_search_field_is_only_passed_until_ok() {
    let world = board_world(1, true);
    let mut app = remote(&world, Lang::De, "displays");
    let search = app.view.search.expect("search field");
    walk(&mut app, Key::ArrowDown, search);
    assert!(
        app.ui.text_parked(),
        "no on-screen keyboard for a field that is passed"
    );
    key(&mut app, Key::ArrowDown);
    assert_ne!(
        app.ui.focused(),
        Some(search),
        "the arrows are not the field's"
    );
    key(&mut app, Key::ArrowUp);
    key(&mut app, Key::Enter);
    assert!(!app.ui.text_parked(), "OK: the keyboard may show");
    type_text(&mut app, "wlan");
    assert_eq!(app.ui.text(search).unwrap(), "wlan");
    key(&mut app, Key::Escape);
    assert!(app.ui.text_parked(), "Back ends typing");
    assert_eq!(
        app.ui.text(search).unwrap(),
        "wlan",
        "and keeps what was typed"
    );
    assert_eq!(app.ui.focused(), Some(search));
}

#[test]
fn the_page_lies_beside_the_list() {
    for (lang, inwards, back) in [
        (Lang::De, Key::ArrowRight, Key::ArrowLeft),
        (Lang::Ar, Key::ArrowLeft, Key::ArrowRight),
    ] {
        let world = board_world(1, true);
        let mut app = remote(&world, lang, "sound");
        let item = app
            .view
            .node(Act::Area(index_of("sound").unwrap()))
            .unwrap();
        walk(&mut app, Key::ArrowDown, item);
        assert_eq!(app.ui.focused(), Some(item));
        let list = app.ui.rect(item).unwrap();
        key(&mut app, inwards);
        let stop = app.ui.focused().unwrap();
        let page = app.ui.rect(stop).unwrap();
        let beside = if lang == Lang::Ar {
            page.x + page.w <= list.x + 0.5
        } else {
            page.x + 0.5 >= list.x + list.w
        };
        assert!(stop != item && beside, "{lang:?}: {page:?} beside {list:?}");
        // a slider or a choice of the page keeps Left and Right; from any other stop the
        // same key the other way leads back into the list
        let keeps = matches!(
            app.ui.widget(stop),
            Some(Widget::Slider(_) | Widget::RadioGroup(_) | Widget::Tabs(_))
        );
        if !keeps {
            key(&mut app, back);
            let again = app.ui.rect(app.ui.focused().unwrap()).unwrap();
            assert!((again.x - list.x).abs() < 0.5, "{lang:?}: back in the list");
        }
    }
}

#[test]
fn a_slider_of_a_page_is_set_sideways_and_left_with_down() {
    let world = living::living_world();
    let mut app = remote(&world, Lang::De, "sound");
    let order = app.ui.focus_order();
    let slider = order
        .iter()
        .copied()
        .find(|id| matches!(app.ui.widget(*id), Some(Widget::Slider(_))))
        .expect("the sound page has a volume slider");
    walk(&mut app, Key::ArrowDown, slider);
    let before = app.ui.value(slider).unwrap();
    key(&mut app, Key::ArrowLeft);
    assert!(app.ui.value(slider).unwrap() < before, "Left turns it down");
    key(&mut app, Key::ArrowDown);
    assert_ne!(app.ui.focused(), Some(slider), "Down leads on");
}

/// OK on an area builds the page anew (`Ui::clear`): the remote control must still lead on
/// afterwards – the first version lost it with the first rebuild.
#[test]
fn after_ok_on_an_area_the_remote_control_still_leads_on() {
    let world = living::living_world();
    let mut app = remote(&world, Lang::De, "wifi");
    let item = app
        .view
        .node(Act::Area(index_of("sound").unwrap()))
        .unwrap();
    walk(&mut app, Key::ArrowDown, item);
    key(&mut app, Key::Enter);
    assert_eq!(AREAS[app.state.area].id, "sound");
    assert!(app.ui.is_remote());
    let order = app.ui.focus_order();
    assert!(
        !order.iter().any(|id| is_scroll(&app, *id)),
        "the lists are no stops"
    );
    let last = order[order.len() - 1];
    let passed = walk(&mut app, Key::ArrowDown, last);
    assert_eq!(
        passed.last(),
        Some(&last),
        "Down reaches the end of the new page"
    );
    let slider = order
        .iter()
        .find(|id| matches!(app.ui.widget(**id), Some(Widget::Slider(_))))
        .expect("the volume");
    assert!(passed.contains(slider), "past the slider");
}
