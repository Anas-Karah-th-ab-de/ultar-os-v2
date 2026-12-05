//! Back from every page below an area (UI-UMBAU S15): the back button, Escape and Alt with the
//! arrow to the start edge (Alt+Left in English, Alt+Right in Arabic – DESKTOP-SPEC §2) go
//! one level up; the arrow to the end edge does not.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::state::SubPage;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn press(app: &mut App, act: Act) {
    let node = app
        .view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"));
    app.ui.scroll_into_view(node).unwrap();
    click(app, node);
}

/// The arrow to the start and to the end edge of `lang`.
fn arrows(lang: Lang) -> (Key, Key) {
    if lang == Lang::Ar {
        (Key::ArrowRight, Key::ArrowLeft)
    } else {
        (Key::ArrowLeft, Key::ArrowRight)
    }
}

#[test]
fn night_light_goes_back_by_button_escape_and_alt_arrow() {
    for lang in [Lang::Ar, Lang::En] {
        let world = board_world(3, true);
        let size = content_size(1440.0, 900.0);
        let mut app = app(&world, lang, ThemeKind::Dark, size, "displays");
        let (start, end) = arrows(lang);
        press(&mut app, Act::DisplayNightlightMore);
        assert_eq!(app.state.sub, SubPage::NightLight);
        press(&mut app, Act::NightBack);
        assert_eq!(app.state.sub, SubPage::None, "{lang:?}: button");
        press(&mut app, Act::DisplayNightlightMore);
        key(&mut app, Key::Escape);
        assert_eq!(app.state.sub, SubPage::None, "{lang:?}: Escape");
        press(&mut app, Act::DisplayNightlightMore);
        alt_key(&mut app, end);
        assert_eq!(app.state.sub, SubPage::NightLight, "{lang:?}: Alt+end edge");
        alt_key(&mut app, start);
        assert_eq!(app.state.sub, SubPage::None, "{lang:?}: Alt+start edge");
        assert_eq!(app.state.area, index_of("displays").unwrap());
    }
}

#[test]
fn the_account_page_goes_back_by_button_escape_and_alt_arrow() {
    // since the portal sign-in (main 7a901659) the account page has no page below it: its
    // back goes one level up, to the area the person came from
    let world = board_world(3, false);
    let size = content_size(1440.0, 900.0);
    let accounts = index_of("accounts").unwrap();
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "displays");
    press(&mut app, Act::Area(accounts));
    assert_eq!(app.state.area, accounts);
    alt_key(&mut app, Key::ArrowLeft);
    assert_eq!(app.state.area, accounts, "the arrow to the end edge stays");
    key(&mut app, Key::Escape);
    assert_eq!(app.state.area, index_of("displays").unwrap(), "Escape");
    press(&mut app, Act::Area(accounts));
    alt_key(&mut app, Key::ArrowRight);
    assert_eq!(
        app.state.area,
        index_of("displays").unwrap(),
        "Alt+start edge"
    );
    press(&mut app, Act::Area(accounts));
    press(&mut app, Act::AccountBack);
    assert_eq!(
        app.state.area,
        index_of("displays").unwrap(),
        "the button too"
    );
    assert_eq!(app.state.sub, SubPage::None);
}

#[test]
fn a_compact_page_goes_back_to_the_list() {
    for lang in [Lang::Ar, Lang::En] {
        let world = board_world(1, true);
        let compact = Size::new(360.0, 712.0);
        let mut app = app(&world, lang, ThemeKind::Dark, compact, "displays");
        key(&mut app, Key::Escape);
        assert!(app.state.compact_list, "{lang:?}: Escape");
        let displays = app.view.node(Act::Area(index_of("displays").unwrap()));
        click(&mut app, displays.expect("displays in the list"));
        assert!(!app.state.compact_list);
        alt_key(&mut app, arrows(lang).0);
        assert!(app.state.compact_list, "{lang:?}: Alt+start edge");
    }
}

#[test]
fn escape_in_the_search_field_clears_it_and_stays() {
    let world = board_world(3, true);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "displays");
    press(&mut app, Act::DisplayNightlightMore);
    let search = app.view.search.expect("search");
    click(&mut app, search);
    type_text(&mut app, "dark");
    key(&mut app, Key::Escape);
    assert_eq!(
        app.state.sub,
        SubPage::NightLight,
        "the first Escape only clears the search"
    );
}
