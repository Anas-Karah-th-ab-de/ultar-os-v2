//! The look of the window (UI plan B3, B3a, rule R4; scenarios S07, S08): the theme in effect
//! comes from settingsd (`appearance.theme.effective`, `auto` resolved there) through
//! `ultar-look`; a change of the theme never moves the person away from where they are.

mod common;

use common::*;
use ultar_bus::messages::settings::SettingValue;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::index_of;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::SubPage;
use ultar_settings::App;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

/// The quick settings (or the helper) change `appearance.theme`; settingsd announces it.
fn choose_theme(world: &Shared, choice: &str) {
    let mut w = world.borrow_mut();
    let panels = w.panels.as_mut().expect("panels");
    let item = panels
        .iter_mut()
        .flat_map(|p| p.items.iter_mut())
        .find(|i| i.key == ultar_look::keys::THEME)
        .expect("theme setting");
    item.value = SettingValue::Text(choice.into());
    w.changed = true;
}

fn node(app: &App, act: Act) -> ultar_ui::ui::NodeId {
    app.view
        .node(act)
        .unwrap_or_else(|| panic!("{act:?} not shown"))
}

/// Where the person is: area, sub-page, the list of the compact window, the focused control
/// (by its action) and the page's scroll.
fn place(app: &mut App) -> (usize, SubPage, bool, Option<Act>, f32) {
    let scroll = app
        .view
        .main
        .and_then(|m| app.ui.scroll_offset(m).ok())
        .unwrap_or(0.0);
    let focus = app.ui.focused().and_then(|n| app.view.act(n));
    (
        app.state.area,
        app.state.sub,
        app.state.compact_list,
        focus,
        scroll,
    )
}

/// Dark -> light -> auto (at night: dark) -> dark; returns the theme after each step.
fn the_four_changes(world: &Shared, app: &mut App) -> Vec<ThemeKind> {
    let mut seen = Vec::new();
    for choice in ["dark", "light", "auto", "dark"] {
        choose_theme(world, choice);
        app.poll().expect("poll");
        seen.push(app.ui.env().theme);
    }
    seen
}

/// S07 (Settings side): every change of the theme reaches the window at the next poll, `auto`
/// as settingsd resolves it (by day light, by night dark), without a new start.
#[test]
fn s07_the_window_follows_the_theme_in_effect() {
    let world = board_world(3, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "about",
    );
    use ThemeKind::{Dark, Light};
    assert_eq!(
        the_four_changes(&world, &mut app),
        [Dark, Light, Dark, Dark]
    );
    // auto by day is light: the window takes the effect, never the word `auto`
    world.borrow_mut().system.minute = 12 * 60;
    choose_theme(&world, "auto");
    app.poll().expect("poll");
    assert_eq!(app.ui.env().theme, Light);
    assert!(app.look().is_light());
    // the accent and the text size of the panels come through the same model
    assert_eq!(
        app.look().font_percent,
        80,
        "the fixture's 14 % is held at 80 %"
    );
}

/// S08 / B3a: on a sub-page (Displays › Night light) the theme changes four times; the window
/// stays on the same sub-page with the same focus and scroll, and Back leads one level up.
#[test]
fn s08_a_sub_page_survives_theme_changes_and_back_goes_one_level_up() {
    let world = board_world(3, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "displays",
    );
    let more = node(&app, Act::DisplayNightlightMore);
    click(&mut app, more);
    assert_eq!(app.state.sub, SubPage::NightLight);
    let back = node(&app, Act::NightBack);
    app.ui.focus(back).expect("focus");
    let before = place(&mut app);
    assert_eq!(before.3, Some(Act::NightBack));
    let seen = the_four_changes(&world, &mut app);
    assert_eq!(
        seen,
        [
            ThemeKind::Dark,
            ThemeKind::Light,
            ThemeKind::Dark,
            ThemeKind::Dark
        ]
    );
    assert_eq!(
        place(&mut app),
        before,
        "same area, sub-page, focus and scroll"
    );
    key(&mut app, Key::Enter);
    assert_eq!(app.state.sub, SubPage::None, "Back: one level up");
    assert_eq!(
        app.state.area,
        index_of("displays").unwrap(),
        "still Displays"
    );
}

/// S08 in the compact window: the open page stays open through the changes and Back returns
/// to the list (one level), not further.
#[test]
fn s08_the_compact_page_survives_theme_changes() {
    let world = board_world(1, true);
    let mut app = app(
        &world,
        Lang::En,
        ThemeKind::Dark,
        Size::new(360.0, 712.0),
        "appearance",
    );
    assert!(!app.state.compact_list, "the page is open");
    let before = place(&mut app);
    the_four_changes(&world, &mut app);
    assert_eq!(place(&mut app), before);
    let back = node(&app, Act::Back);
    click(&mut app, back);
    assert!(app.state.compact_list, "Back: the list");
    assert_eq!(app.state.area, index_of("appearance").unwrap());
}

/// S08 when the theme is changed on its own page: the choice is made here, settingsd answers,
/// the window changes and the page with its focus stays.
#[test]
fn s08_changing_the_theme_on_its_page_keeps_the_page_and_the_focus() {
    let world = board_world(3, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "appearance",
    );
    let theme = node(&app, Act::PanelItem(0));
    click(&mut app, theme);
    key(&mut app, Key::ArrowDown);
    key(&mut app, Key::Enter);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("settings.set appearance.theme=Text(\"light\")")
    );
    world.borrow_mut().changed = true;
    let before = place(&mut app);
    app.poll().expect("poll");
    assert_eq!(app.ui.env().theme, ThemeKind::Light);
    let after = place(&mut app);
    assert_eq!((after.0, after.1, after.2), (before.0, before.1, before.2));
    assert_eq!(
        after.3,
        Some(Act::PanelItem(0)),
        "the focus stays on the theme choice"
    );
    assert_eq!(app.state.area, index_of("appearance").unwrap());
}

/// The selected entry of the theme row as the page shows it.
fn shown_theme(app: &App) -> usize {
    match app.ui.widget(node(app, Act::PanelItem(0))) {
        Some(ultar_ui::widgets::Widget::Select(s)) => s.selected,
        other => panic!("the theme row is a choice: {other:?}"),
    }
}

/// N14 (device test .70): a value changed elsewhere (quick settings over the bus) shows in its
/// row at once – the page reads settingsd again and keeps the focus and the scroll (R4).
#[test]
fn n14_a_row_shows_a_value_changed_elsewhere() {
    let world = board_world(3, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "appearance",
    );
    assert_eq!(shown_theme(&app), 0, "dark");
    let row = node(&app, Act::PanelItem(0));
    app.ui.focus(row).expect("focus");
    choose_theme(&world, "light");
    app.poll().expect("poll");
    assert_eq!(shown_theme(&app), 1, "the row shows light");
    assert_eq!(
        place(&mut app).3,
        Some(Act::PanelItem(0)),
        "the focus stays"
    );
    choose_theme(&world, "dark");
    app.poll().expect("poll");
    assert_eq!(shown_theme(&app), 0, "and dark again");
}
