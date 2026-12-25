//! Rows nothing follows yet (UI-UMBAU B4, rule R2): hidden in the normal view, shown disabled
//! with their note while the developer option "show planned settings" is on; an area made only
//! of them says so.

mod common;
mod groups_world;

use common::*;
use groups_world::*;
// the wide window of the groups world, not the one of the click tests in `common`
use groups_world::wide;
use ultar_bus::messages::settings::{ChoiceInfo, ItemKind, SettingValue};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;

/// A click on the (disabled) screen sharing switch stores nothing.
fn screen_switch_stores_nothing(
    world: &ultar_settings::service::fake::Shared,
    app: &mut ultar_settings::App,
) {
    world.borrow_mut().log.clear();
    let screen = app.view.node(Act::PanelItem(5)).expect("screen switch");
    click(app, screen);
    assert!(log(world).is_empty(), "{:?}", log(world));
}

#[test]
fn settings_nothing_follows_are_hidden_until_the_developer_option_shows_them() {
    let world = world();
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        planned(&world, false);
        let mut app = wide(&world, lang, "sharing");
        let note = app
            .ui
            .translator()
            .t("app.settings.panel.not_yet")
            .into_owned();
        // Normal view: only the rows that take effect, no note anywhere (R2).
        assert!(!texts(&mut app).contains(&note), "{lang:?}");
        // the device's name (0): the mesh follows it
        let name = app.view.node(Act::PanelItem(0)).expect("device name");
        assert!(!app.ui.is_disabled(name), "{lang:?}");
        for index in 1..6 {
            assert!(
                app.view.node(Act::PanelItem(index)).is_none(),
                "{lang:?}: planned row {index} is shown"
            );
        }
        let developer = app.view.node(Act::PanelItem(8)).expect("developer option");
        // SSH (6) and the remote control (7): ultar-sshd follows them
        let sshd = [6, 7].map(|i| app.view.node(Act::PanelItem(i)).is_some());
        assert_eq!(sshd, [true, true], "{lang:?}: ssh, remote control");
        // The developer option shows them, at once: disabled, each with its note.
        click(&mut app, developer);
        assert_eq!(
            log(&world).last().map(String::as_str),
            Some("settings.set developer.show_planned_settings=Flag(true)")
        );
        planned(&world, true);
        let mut app = wide(&world, lang, "sharing");
        let shown = texts(&mut app);
        let notes = shown.iter().filter(|t| **t == note).count();
        assert!(notes >= 5, "{lang:?}: a note on every row, found {notes}");
        for index in 1..6 {
            let control = app.view.node(Act::PanelItem(index)).expect("control");
            assert!(
                app.ui.is_disabled(control),
                "{lang:?}: row {index} is enabled"
            );
        }
        screen_switch_stores_nothing(&world, &mut app);
    }
    // Mouse: scrolling direction reaches the compositor; touchpad gestures (nothing follows
    // them yet) are hidden in the normal view.
    planned(&world, false);
    let mut app = wide(&world, Lang::En, "mouse");
    let natural = app.view.node(Act::PanelItem(0)).expect("natural scrolling");
    assert!(
        app.view.node(Act::PanelItem(1)).is_none(),
        "gestures hidden"
    );
    assert!(!app.ui.is_disabled(natural));
    click(&mut app, natural);
    assert_eq!(
        log(&world).last().map(String::as_str),
        Some("settings.set pointer.natural_scroll=Flag(true)")
    );
}

#[test]
fn areas_made_only_of_planned_settings_say_so_until_the_developer_option_shows_them() {
    let world = world();
    for area in ["printers", "cells"] {
        planned(&world, false);
        let mut app = wide(&world, Lang::En, area);
        let tr = app.ui.translator().clone();
        let shown = texts(&mut app);
        let empty = tr.t("app.settings.panel.planned_only").into_owned();
        assert!(shown.contains(&empty), "{area}: {shown:?}");
        assert!(app.view.node(Act::PanelItem(0)).is_none(), "{area}");
        // The developer option lists the rows, disabled with their note.
        planned(&world, true);
        let app = wide(&world, Lang::En, area);
        let row = app.view.node(Act::PanelItem(0)).expect("planned row");
        assert!(app.ui.is_disabled(row), "{area}");
    }
    // the backup has an app that follows its settings (OFFEN-PLAN 11.23 b)
    planned(&world, false);
    let app = wide(&world, Lang::En, "backup");
    let row = app.view.node(Act::PanelItem(0)).expect("the switch");
    assert!(!app.ui.is_disabled(row));
}

/// The kind of background (OFFEN-PLAN 9.12): the row takes effect and offers the system's
/// picture and the person's own one – not the slide show, which nothing follows yet.
#[test]
fn the_background_offers_the_systems_picture_and_the_own_one() {
    const MODE: &str = "appearance.wallpaper.mode";
    let world = world();
    let choice = |id: &str| ChoiceInfo {
        id: id.into(),
        label: Text::key(&format!("settings.{MODE}.choice.{id}")),
    };
    let choices = ["picture", "custom", "slideshow"].map(choice).to_vec();
    let kind = ItemKind::Choice { choices };
    let mode = row(MODE, kind, SettingValue::Text("picture".into()));
    let mut panels = all_panels();
    panels.retain(|p| p.id != "appearance");
    panels.push(panel("appearance", vec![mode]));
    world.borrow_mut().panels = Some(panels);
    let mut app = wide(&world, Lang::De, "appearance");
    let select = app.view.node(Act::PanelItem(0)).expect("the row");
    let Some(ultar_ui::widgets::Widget::Select(shown)) = app.ui.widget(select) else {
        panic!("no list");
    };
    assert_eq!(shown.options.len(), 2, "{:?}", shown.options);
    let action = ultar_ui::event::Action {
        node: select,
        kind: ultar_ui::event::ActionKind::Selected(1),
    };
    app.actions(vec![action]).unwrap();
    let stored = format!("settings.set {MODE}=Text(\"custom\")");
    assert_eq!(log(&world).last(), Some(&stored));
}
