//! The screen reader on Settings › Accessibility (OFFEN-PLAN 1.5, board SettingsScreenReader): its
//! rows in a card of their own, and what they cannot say: that it has no voice on this device, and
//! its keys while it is on.
mod common;
mod groups_world;
mod pages_world;

use pages_world::*;
use ultar_bus::messages::reader::ReaderState;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::widgets::{Badge, Label, Widget};
use ultar_ui::Rect;

fn world(state: Option<ReaderState>) -> Shared {
    world_of(state, &["accessibility.screen_reader"])
}

/// A device whose Accessibility has the rows `keys`.
fn world_of(state: Option<ReaderState>, keys: &[&str]) -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.told.reader = state;
        let panels = w.panels.as_mut().unwrap();
        panels.retain(|p| p.id != "accessibility");
        let rows = keys.iter().map(|key| groups_world::flag(key)).collect();
        panels.push(groups_world::panel("accessibility", rows));
    }
    world
}

fn state(on: bool, voice: bool) -> Option<ReaderState> {
    Some(ReaderState { on, voice })
}

#[test]
fn the_switch_has_an_effect_and_the_keys_are_listed_while_it_reads() {
    for lang in LANGS {
        let world = world(state(false, true));
        let mut app = tall(&world, lang, "accessibility", 1100.0);
        assert!(app.view.node(Act::PanelItem(0)).is_some(), "{lang:?}");
        assert!(!said(&mut app).contains("Super + Alt + S"));
        toggle(&mut app, Act::PanelItem(0), true);
        // the reader says that it is on: the page shows its keys by itself
        world.borrow_mut().told.reader = state(true, true);
        app.poll().unwrap();
        assert!(said(&mut app).contains("Super + Alt + S"), "{lang:?}");
        // each as the caps of its keys
        let caps = caps(&app);
        assert_eq!(caps.len(), 10, "{lang:?}");
        assert!(
            caps.contains(&Badge::key_cap("Super + Alt + S")),
            "{caps:?}"
        );
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ober-bildschirmleser-{}", lang.code()));
    }
}

#[test]
fn a_device_without_a_voice_says_so() {
    let mut app = tall(
        &world(state(false, false)),
        Lang::En,
        "accessibility",
        900.0,
    );
    assert!(said(&mut app).contains("no voice on this device"));
    let mut app = tall(&world(state(false, true)), Lang::En, "accessibility", 900.0);
    assert!(!said(&mut app).contains("no voice"));
    let mut app = tall(&world(None), Lang::En, "accessibility", 900.0);
    assert!(!said(&mut app).contains("no voice"));
}

/// All that stands on the page as the cap of a key.
fn caps(app: &App) -> Vec<Badge> {
    let (mut found, mut open) = (Vec::new(), vec![app.ui.root()]);
    while let Some(id) = open.pop() {
        if let Some(Widget::Badge(badge)) = app.ui.widget(id) {
            let is_cap = matches!(&badge.label, Label::Data(keys) if
                *badge == Badge::key_cap(keys.trim_matches(['\u{2068}', '\u{2069}'])));
            found.extend(is_cap.then(|| badge.clone()));
        }
        open.extend(app.ui.children(id));
    }
    found
}

/// Where the heading over the reader's own rows stands.
fn heading(app: &mut App) -> Option<Rect> {
    let name = Some(Label::key("app.settings.reader.title"));
    let tree = app.ui.a11y_tree();
    tree.into_iter().find(|n| n.name == name).map(|n| n.rect)
}

/// The other rows first, then the reader's under its name; every switch still turns its own row.
#[test]
fn the_readers_rows_have_a_card_of_their_own() {
    let rows = ["large_text", "screen_reader", "zoom", "reader_rate"];
    let rows = rows.map(|row| format!("accessibility.{row}"));
    let keys: Vec<&str> = rows.iter().map(String::as_str).collect();
    for lang in LANGS {
        let world = world_of(state(false, true), &keys);
        let mut app = tall(&world, lang, "accessibility", 1100.0);
        let title = heading(&mut app).expect("the reader's name");
        for (i, key) in keys.iter().enumerate() {
            let switch = app.view.node(Act::PanelItem(i)).expect("a row");
            let below = app.ui.rect(switch).unwrap().y > title.bottom();
            assert_eq!(below, key.contains("reader"), "{lang:?}: {key}");
            toggle(&mut app, Act::PanelItem(i), true);
            let told = common::log(&world).last().cloned().unwrap_or_default();
            assert!(told.contains(key), "{lang:?}: {key} – {told}");
        }
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        // without a row of the reader no card of it, and none left empty where it has them all
        let without = world_of(None, &["accessibility.zoom"]);
        let mut app = tall(&without, lang, "accessibility", 900.0);
        assert!(heading(&mut app).is_none(), "{lang:?}");
        assert!(app.view.node(Act::PanelItem(0)).is_some());
    }
}
