//! Values per person (OFFEN-PLAN 1.6): each person reads and changes only their own values,
//! the device-wide ones stay shared; the default file is taken over by every person.

use super::super::testkit::*;
use super::super::*;
use crate::schema::{Panel, Registry, Risk, SettingDef};
use crate::value::Value;

const THEME: &str = "appearance.theme";
const POWER: &str = "power.mode";

fn has_changed(events: &[Event], key: &str, value: &Value) -> bool {
    events.contains(&changed(key, value.clone()))
}

#[test]
fn each_person_has_own_values_and_device_values_stay_shared() {
    let kit = Kit::new("core-person-own");
    let mut core = kit.open();
    core.set_person(Some("anna")).unwrap();
    core.set(&admin(), THEME, Value::text("light")).unwrap();
    core.set(&admin(), POWER, Value::text("performance"))
        .unwrap();
    core.take_events();

    core.set_person(Some("bert")).unwrap();
    let events = core.take_events();
    // counter-check: Bert does not read Anna's own value …
    assert_eq!(core.get(THEME), Ok(Value::text("dark")));
    assert!(has_changed(&events, THEME, &Value::text("dark")));
    assert!(has_changed(
        &events,
        "appearance.theme.effective",
        &Value::text("dark")
    ));
    // … but the device-wide one
    assert_eq!(core.get(POWER), Ok(Value::text("performance")));
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Changed { key, .. } if key == POWER)));

    // Bert's change does not reach Anna
    core.set(&admin(), THEME, Value::text("auto")).unwrap();
    core.set_person(Some("anna")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("light")));
    core.set_person(Some("bert")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("auto")));
    assert_eq!(core.person(), Some("bert"));
}

#[test]
fn values_per_person_survive_a_restart_in_their_own_files() {
    let kit = Kit::new("core-person-files");
    let mut core = kit.open();
    core.set_person(Some("anna")).unwrap();
    core.set(&admin(), THEME, Value::text("light")).unwrap();
    core.set_person(Some("bert")).unwrap();
    core.set(&admin(), THEME, Value::text("auto")).unwrap();
    core.flush().unwrap();
    assert!(
        !core.store.is_dirty(),
        "the parked file of Anna was written too"
    );
    let text = |name: &str| std::fs::read_to_string(kit.dir.path().join(name)).unwrap();
    assert!(text("person-anna.toml").contains("light"));
    assert!(!text("person-anna.toml").contains("auto"));
    assert!(text("person-bert.toml").contains("auto"));
    drop(core);

    let mut core = kit.open();
    assert_eq!(core.person(), None);
    assert_eq!(core.get(THEME), Ok(Value::text("dark")), "the default file");
    core.set_person(Some("anna")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("light")));
    core.set_person(Some("bert")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("auto")));
}

#[test]
fn the_values_from_before_are_taken_over_by_every_person_without_a_file() {
    let kit = Kit::new("core-person-migrate");
    // before values were kept per person: everything is in the default file
    let mut core = kit.open();
    core.set(&admin(), THEME, Value::text("light")).unwrap();
    core.set(&admin(), "bar.layout", Value::text("top_bar_dock"))
        .unwrap();
    core.flush().unwrap();
    drop(core);
    let default = kit.dir.path().join("user-anas.toml");
    let before = std::fs::read_to_string(&default).unwrap();

    let mut core = kit.open();
    core.set_person(Some("anna")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("light")));
    assert_eq!(core.get("bar.layout"), Ok(Value::text("top_bar_dock")));
    core.flush().unwrap();
    assert!(
        kit.dir.path().join("person-anna.toml").exists(),
        "taken over into her own file"
    );
    // her change afterwards stays hers; the default file is left as it was
    core.set(&admin(), THEME, Value::text("auto")).unwrap();
    core.set_person(Some("bert")).unwrap();
    assert_eq!(
        core.get(THEME),
        Ok(Value::text("light")),
        "Bert takes over too"
    );
    core.flush().unwrap();
    assert_eq!(std::fs::read_to_string(&default).unwrap(), before);
    // counter-check: a person who already has a file does not get the default values again
    core.set_person(None).unwrap();
    core.set(&admin(), THEME, Value::text("dark")).unwrap();
    core.set_person(Some("anna")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("auto")));
}

#[test]
fn an_unusable_name_counts_as_nobody_and_the_same_person_changes_nothing() {
    let kit = Kit::new("core-person-name");
    let mut core = kit.open();
    core.set(&admin(), THEME, Value::text("light")).unwrap();
    core.take_events();
    core.set_person(Some("../anna")).unwrap();
    assert_eq!(core.person(), None);
    assert_eq!(core.get(THEME), Ok(Value::text("light")));
    assert!(core.take_events().is_empty());
    assert!(!kit.dir.path().join("person-..").exists());
    core.set_person(Some("anna")).unwrap();
    core.take_events();
    core.set_person(Some("anna")).unwrap();
    assert!(core.take_events().is_empty());
    assert_eq!(core.owner_of(THEME), Some("anna".into()));
    assert_eq!(core.owner_of(POWER), None, "device-wide: nobody's own");
    core.set_person(None).unwrap();
    assert_eq!(core.owner_of(THEME), None);
}

fn registry_with_provisional_own_value() -> Registry {
    Registry::builder()
        .version(1)
        .setting(
            SettingDef::choice(
                "appearance.theme",
                Panel::Appearance,
                &["dark", "light"],
                "dark",
            )
            .risk(Risk::ConfirmRevert { seconds: 15 }),
        )
        .build()
        .unwrap()
}

#[test]
fn a_provisional_own_value_is_taken_back_when_another_person_comes_in_front() {
    let kit = Kit::new("core-person-pending");
    let mut config = kit.config();
    config.registry = std::sync::Arc::new(registry_with_provisional_own_value());
    let (mut core, _) = Core::open(config).unwrap();
    core.set_person(Some("anna")).unwrap();
    core.set(&admin(), THEME, Value::text("light")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("light")), "provisional");
    core.take_events();
    core.set_person(Some("bert")).unwrap();
    let events = core.take_events();
    assert!(events.contains(&Event::Resolved {
        key: THEME.into(),
        outcome: PendingOutcome::Reverted,
        value: Value::text("dark"),
    }));
    assert!(has_changed(&events, THEME, &Value::text("dark")));
    assert_eq!(core.store.journal().count(), 0);
    // counter-check: it was never kept for Anna either
    core.set_person(Some("anna")).unwrap();
    assert_eq!(core.get(THEME), Ok(Value::text("dark")));
}
