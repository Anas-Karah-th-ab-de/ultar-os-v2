//! `region.language` follows the language packs while the daemon runs: a pack installed after
//! the start is offered and can be chosen, a removed one disappears – no restart (UI plan §3.6).

use super::super::testkit::*;
use crate::error::SettingsError;
use crate::schema::ValueError;
use crate::value::Value;
use ultar_bus::messages::settings::ItemKind;

fn language_choices(core: &super::super::Core) -> Vec<String> {
    let panels = core.list(&admin(), Some("region")).unwrap();
    let item = panels
        .iter()
        .flat_map(|p| p.items.iter())
        .find(|item| item.key == "region.language")
        .expect("region.language is listed");
    match &item.kind {
        ItemKind::Choice { choices } => choices.iter().map(|c| c.id.clone()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pack_installed_or_removed_while_running_changes_the_choices() {
    let kit = Kit::new("core-language-packs");
    let mut core = kit.open_with_panel();
    let before = language_choices(&core);
    assert_eq!(&before[..2], ["ar", "en"], "built-in languages first");
    assert!(!before.contains(&"ps".to_owned()));
    assert_eq!(
        core.set(&admin(), "region.language", Value::text("ps")),
        Err(SettingsError::Value(ValueError::UnknownChoice))
    );

    // the Store unpacks Pashto after the daemon started
    let root = std::env::temp_dir().join(format!("settingsd-ps-{}", std::process::id()));
    let dir = root.join("ps");
    std::fs::create_dir_all(&dir).unwrap();
    let toml =
        "tag = \"ps\"\nname = \"پښتو\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"en\"\n";
    std::fs::write(dir.join("lang.toml"), toml).unwrap();
    ultar_i18n::registry::register_dir(&dir).unwrap();
    assert!(language_choices(&core).contains(&"ps".to_owned()));
    assert_eq!(
        core.set(&admin(), "region.language", Value::text("ps")),
        Ok(true)
    );
    assert_eq!(core.get("region.language"), Ok(Value::text("ps")));

    // removed again: gone from the list once the folders were read again
    std::fs::remove_dir_all(&root).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert!(!language_choices(&core).contains(&"ps".to_owned()));
    assert_eq!(
        core.set(&admin(), "region.language", Value::text("ps")),
        Err(SettingsError::Value(ValueError::UnknownChoice))
    );
    assert_eq!(
        core.set(&admin(), "region.language", Value::text("en")),
        Ok(true)
    );
}
