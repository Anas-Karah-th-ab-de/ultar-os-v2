//! The search of Settings (UI plan L6, §3.4): areas by name and synonyms – Arabic without
//! vowel marks and in its spellings –, settings rows (the click opens the page, scrolls to the
//! row and highlights it for a moment), grouped results in the content pane, an empty result
//! with suggestions, and the keyboard: Ctrl+F, or simply typing.

mod common;
mod groups_world;

use common::*;
use groups_world::{wide, world};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, AREAS};
use ultar_settings::App;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;

fn search(app: &mut App, text: &str) {
    let field = app.view.search.expect("search");
    click(app, field);
    type_text(app, text);
}

fn found_areas(app: &App) -> Vec<&'static str> {
    app.view
        .page
        .entries()
        .iter()
        .filter_map(|(_, a)| match a {
            Act::Area(i) => Some(AREAS[*i].id),
            _ => None,
        })
        .collect()
}

#[test]
fn arabic_finds_wifi_in_every_spelling_and_without_vowel_marks() {
    let world = world();
    // without the space, the full name, with vowel marks, with a hamza on the alef
    let spellings = [
        "\u{0648}\u{0627}\u{064A}\u{0641}\u{0627}\u{064A}",
        "\u{0627}\u{0644}\u{0634}\u{0628}\u{0643}\u{0629} \u{0627}\u{0644}\u{0644}\u{0627}\u{0633}\u{0644}\u{0643}\u{064A}\u{0629}",
        "\u{0648}\u{064E}\u{0627}\u{064A} \u{0641}\u{064E}\u{0627}\u{064A}",
        "wifi",
    ];
    for text in spellings {
        let mut app = wide(&world, Lang::Ar, "displays");
        search(&mut app, text);
        let wifi = index_of("wifi").unwrap();
        assert!(app.view.nav_areas.contains(&wifi), "{text}: sidebar");
        assert!(app.state.results, "{text}: results shown");
        assert_eq!(found_areas(&app).first(), Some(&"wifi"), "{text}: results");
    }
}

#[test]
fn a_row_found_opens_its_page_scrolled_to_it_and_highlighted_for_a_moment() {
    let world = world();
    let mut app = wide(&world, Lang::En, "displays");
    search(&mut app, "remote control");
    let row = app.view.node(Act::SearchRow(0)).expect("the row found");
    click(&mut app, row);
    assert_eq!(app.state.area, index_of("sharing").unwrap());
    assert!(!app.state.results, "the page instead of the results");
    let mark = app.view.highlight.expect("the row is highlighted");
    // it is in view
    app.ui.layout();
    let main = app.view.main.expect("main");
    let (r, view) = (app.ui.rect(mark).unwrap(), app.ui.rect(main).unwrap());
    assert!(
        r.y >= view.y && r.y + r.h <= view.y + view.h + 1.0,
        "{r:?} in {view:?}"
    );
    // the highlight fades after two seconds of looks
    for _ in 0..ultar_settings::state::HIGHLIGHT_TICKS {
        app.poll().expect("poll");
    }
    assert!(app.state.highlight.is_none());
    assert!(app.view.highlight.is_none(), "drawn without it");
}

#[test]
fn nothing_found_says_so_and_a_suggestion_searches_for_it() {
    let world = world();
    let mut app = wide(&world, Lang::En, "displays");
    search(&mut app, "zzz");
    assert!(app.view.nav_areas.is_empty());
    let suggest = app.view.node(Act::SearchSuggest(0)).expect("suggestions");
    assert!(app.view.node(Act::SearchSuggest(2)).is_some());
    click(&mut app, suggest);
    assert_eq!(app.state.query, "Wi-Fi");
    let field = app.view.search.expect("search");
    assert_eq!(app.ui.text(field).ok(), Some("Wi-Fi"), "the field shows it");
    assert_eq!(found_areas(&app).first(), Some(&"wifi"));
}

#[test]
fn the_results_are_grouped_and_an_empty_field_shows_the_page_again() {
    let world = world();
    let mut app = wide(&world, Lang::En, "displays");
    search(&mut app, "sound");
    assert!(found_areas(&app).contains(&"sound"));
    let field = app.view.search.expect("search");
    for _ in 0.."sound".len() {
        key(&mut app, Key::Backspace);
    }
    assert!(!app.state.results);
    assert!(
        app.view.node(Act::DisplayDetect).is_some(),
        "the Displays page is back"
    );
    assert_eq!(
        app.ui.focused(),
        Some(field),
        "the focus stays in the field"
    );
}

#[test]
fn ctrl_f_and_typing_anywhere_go_to_the_search_field() {
    let world = world();
    let mut app = wide(&world, Lang::En, "displays");
    let field = app.view.search.expect("search");
    let detect = app.view.node(Act::DisplayDetect).expect("a button");
    app.ui.focus(detect).expect("focus");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    app.handle(Event::Key {
        key: Key::Char('f'),
        modifiers: ctrl,
    })
    .expect("ctrl+f");
    assert_eq!(app.ui.focused(), Some(field));
    assert_eq!(app.ui.text(field).ok(), Some(""), "Ctrl+F types nothing");
    // typing on a button: the letters go into the search
    app.ui.focus(detect).expect("focus");
    type_text(&mut app, "blue");
    assert_eq!(app.ui.text(field).ok(), Some("blue"));
    assert!(found_areas(&app).contains(&"bluetooth"));
}

/// Finding in QEMU (25.12.2026): in a low window the list of areas is scrolled to the open one, and
/// the search field above it with it. Ctrl+F gave it the keys where nobody saw it, and the screen
/// reader had nothing to say.
#[test]
fn ctrl_f_brings_a_search_field_back_that_was_scrolled_away() {
    let world = world();
    let size = ultar_ui::Size::new(768.0, 456.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "appearance");
    app.marked_area_in_view();
    app.ui.layout();
    let field = app.view.search.expect("search");
    let seen = |app: &App| {
        let r = app.ui.rect(field).expect("the field");
        r.y >= 0.0 && r.y + r.h <= size.h
    };
    assert!(!seen(&app), "the open area stands far below");
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    app.key(Event::Key {
        key: Key::Char('f'),
        modifiers: ctrl,
    })
    .expect("ctrl+f");
    app.ui.layout();
    assert_eq!(app.ui.focused(), Some(field));
    assert!(seen(&app));
}
