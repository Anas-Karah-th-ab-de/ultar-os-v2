//! Every setting of the schema against the Settings app: it is followed (`wired.rs`) or the app
//! says why it is not offered (`not_offered.rs`) – never a row that only stores a value.

use ultar_settings::not_offered::{why, NOT_OFFERED};
use ultar_settings::wired::{takes_effect, CHECKED_PANELS, WIRED};
use ultar_settingsd::seed::registry;

#[test]
fn every_setting_is_followed_or_says_why_it_is_not_offered() {
    let registry = registry().unwrap();
    let mut open = Vec::new();
    for def in registry.defs() {
        let (key, panel) = (def.key, def.panel.id());
        if CHECKED_PANELS.contains(&panel) {
            let followed = takes_effect(panel, key);
            assert!(!(followed && why(key).is_some()), "{key} is both");
            if !followed && why(key).is_none() {
                open.push(key);
            }
        }
    }
    assert_eq!(open, [""; 0], "nothing follows these, and nobody says why");
}

#[test]
fn both_lists_name_settings_of_the_schema() {
    let registry = registry().unwrap();
    let is_there = |key: &str| {
        registry.defs().iter().any(|def| match key.ends_with('.') {
            true => def.key.starts_with(key),
            false => def.key == key,
        })
    };
    let named = WIRED.iter().chain(NOT_OFFERED).map(|(key, _)| *key);
    let unknown: Vec<&str> = named.filter(|key| !is_there(key)).collect();
    assert_eq!(unknown, [""; 0], "the schema has no such settings");
}
