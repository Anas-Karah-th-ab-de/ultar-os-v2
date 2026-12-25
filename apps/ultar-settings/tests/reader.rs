//! Settings › Accessibility says of the screen reader what its rows cannot (OFFEN-PLAN 1.5):
//! that it has no voice on this device, and its keys while it is on.
mod common;
mod groups_world;
mod pages_world;

use pages_world::*;
use ultar_bus::messages::reader::ReaderState;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;

fn world(state: Option<ReaderState>) -> Shared {
    let world = groups_world::world();
    {
        let mut w = world.borrow_mut();
        w.told.reader = state;
        let panels = w.panels.as_mut().unwrap();
        panels.retain(|p| p.id != "accessibility");
        let rows = vec![groups_world::flag("accessibility.screen_reader")];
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
