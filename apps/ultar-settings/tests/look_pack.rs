//! S09: theme pack A -> B -> "ultar": the window follows `appearance.theme_pack` at once and
//! ends in the system's own look (UI plan B3). A test binary of its own: the pack in use is the
//! program's.

mod common;

use common::*;
use ultar_bus::messages::settings::{ItemKind, PanelInfo, SettingValue};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn pack_dir() -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("settings-packs-{}", std::process::id()));
    for (id, name) in [("pack-a", "A"), ("pack-b", "B")] {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).expect("dir");
        let text = format!("id = \"{id}\"\nversion = \"1\"\nname.en = \"{name}\"\n");
        std::fs::write(dir.join("theme.toml"), text).expect("pack");
    }
    root
}

fn choose_pack(world: &ultar_settings::service::fake::Shared, id: &str) {
    let mut w = world.borrow_mut();
    let panels: &mut Vec<PanelInfo> = w.panels.as_mut().expect("panels");
    let appearance = panels
        .iter_mut()
        .find(|p| p.id == "appearance")
        .expect("appearance");
    let value = SettingValue::Text(id.into());
    match appearance
        .items
        .iter_mut()
        .find(|i| i.key == ultar_look::keys::THEME_PACK)
    {
        Some(item) => item.value = value,
        None => {
            let mut item = appearance.items[0].clone();
            item.key = ultar_look::keys::THEME_PACK.into();
            item.kind = ItemKind::Text {
                format: "name".into(),
            };
            item.value = value;
            appearance.items.push(item);
        }
    }
    w.changed = true;
}

fn active() -> Option<String> {
    ultar_ui::pack::active().map(|p| p.id.clone())
}

#[test]
fn s09_pack_a_then_b_then_the_system_look() {
    let root = pack_dir();
    let world = board_world(3, true);
    let mut app = app(
        &world,
        Lang::Ar,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "appearance",
    );
    let dirs = [root.to_str().expect("utf-8")];
    app.set_pack_dirs(&dirs);
    let area = app.state.area;
    for (id, expected) in [
        ("pack-a", Some("pack-a")),
        ("pack-b", Some("pack-b")),
        ("ultar", None),
    ] {
        choose_pack(&world, id);
        app.poll().expect("poll");
        assert_eq!(active().as_deref(), expected, "{id}");
        assert_eq!(app.look().pack, id);
        assert_eq!(app.state.area, area, "the page stays");
    }
    assert_eq!(
        app.ui.env().theme,
        ThemeKind::Dark,
        "the system's look, the theme unchanged"
    );
    let _ = std::fs::remove_dir_all(&root);
}
