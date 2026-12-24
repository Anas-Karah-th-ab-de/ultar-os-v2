//! Language packs that come and go while Settings runs (`launcher.locales`, OFFEN-PLAN 1.10):
//! the window falls back to English when the pack of its language is removed and speaks the
//! stored language again once the pack is back; without the event nothing is read anew.

mod common;
mod groups_world;

use groups_world::*;
use std::path::Path;
use ultar_bus::messages::settings::{ChoiceInfo, ItemKind, SettingValue};
use ultar_i18n::Lang;

const PACK: &str = "tag = \"ps\"\nname = \"پښتو\"\ndirection = \"rtl\"\nscript = \"Arab\"\n\
                    plural = \"en\"\n";

fn install(dir: &Path) -> Lang {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("lang.toml"), PACK).unwrap();
    ultar_i18n::registry::register_dir(dir).unwrap()
}

#[test]
fn the_window_follows_a_pack_that_goes_and_comes_back() {
    let root = std::env::temp_dir().join(format!("ultar-settings-pack-{}", std::process::id()));
    let dir = root.join("ps");
    let pashto = install(&dir);
    let world = world();
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().unwrap();
        let region = panels.iter_mut().find(|p| p.id == "region").unwrap();
        let choices = vec![ChoiceInfo {
            id: "ps".into(),
            label: ultar_bus::Text::key("settings.region.language.choice.ps"),
        }];
        let stored = SettingValue::Text("ps".into());
        let kind = ItemKind::Choice { choices };
        region.items = vec![row("region.language", kind, stored)];
    }
    let mut app = wide(&world, pashto, "region");
    app.poll().unwrap();
    assert_eq!(app.ui.env().lang, pashto);
    // removed, but nobody said so yet
    std::fs::remove_dir_all(&root).unwrap();
    app.poll().unwrap();
    assert_eq!(app.ui.env().lang, pashto);
    world.borrow_mut().told.locales_changed = true;
    app.poll().unwrap();
    assert_eq!(app.ui.env().lang, Lang::En, "English at once");
    // installed again: the setting still names it
    install(&dir);
    world.borrow_mut().told.locales_changed = true;
    app.poll().unwrap();
    assert_eq!(app.ui.env().lang, pashto);
    let _ = std::fs::remove_dir_all(&root);
}
