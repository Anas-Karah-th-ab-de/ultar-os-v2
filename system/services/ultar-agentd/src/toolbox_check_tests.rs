//! What a model is told of values that can never work, and what the person is asked about.

use super::*;
use ultar_bus::messages::settings::{ChoiceInfo, RiskInfo, ScopeInfo};
use ultar_bus::Text;

fn item(key: &str, kind: ItemKind) -> ItemInfo {
    ItemInfo {
        key: key.to_owned(),
        label: Text::default(),
        description: Text::default(),
        kind,
        value: SettingValue::Flag(false),
        default: SettingValue::Flag(false),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::User,
        writable: true,
        pending: false,
        template: false,
    }
}

fn choice(ids: &[&str]) -> ItemKind {
    let choices = ids.iter().map(|id| ChoiceInfo {
        id: (*id).to_owned(),
        label: Text::default(),
    });
    ItemKind::Choice {
        choices: choices.collect(),
    }
}

fn panels() -> Vec<PanelInfo> {
    let panel = |id: &str, items: Vec<ItemInfo>| PanelInfo {
        id: id.to_owned(),
        title: Text::default(),
        items,
    };
    let text = ItemKind::Text {
        format: "id".into(),
    };
    vec![
        panel("display", vec![item("display.mode", choice(&["extend"]))]),
        panel(
            "appearance",
            vec![
                item("appearance.theme_pack", text),
                item("appearance.theme", choice(&["dark", "light", "auto"])),
            ],
        ),
        panel("assistant", vec![item("assistant.act", ItemKind::Toggle)]),
    ]
}

/// "ui_theme" is what the large model wrote on the device (25.12.2026).
#[test]
fn a_setting_there_is_not_comes_back_with_those_that_are_near() {
    let near = |key: &str, value: &str| {
        let told = no_setting(&panels(), key, value);
        assert!(told.starts_with("no such setting; nothing was changed"));
        told.split_once("like it: ")
            .map(|(_, near)| near.to_owned())
    };
    assert_eq!(
        near("ui_theme", "light").as_deref(),
        Some("appearance.theme [dark|light|auto], appearance.theme_pack [text:id]")
    );
    let dark = near("dark_mode", "true").unwrap();
    assert!(dark.contains("appearance.theme [") && dark.contains("display.mode ["));
    // a word that says nothing, but a value only one of them knows
    assert_eq!(
        near("helligkeit_ui", "auto").as_deref(),
        Some("appearance.theme [dark|light|auto]")
    );
    // counter-checks: nothing is near; the helper's own switches are never offered
    assert_eq!(near("frobnicate", "42"), None);
    assert_eq!(near("act", "true"), None);
}

#[test]
fn values_no_device_takes_are_named_and_the_others_pass() {
    let told = |tool: &str, name: &str, value: &str| {
        let call = Call::new(tool, &[(name, value)]);
        no_value(tool, &call)
    };
    for (tool, name, bad, good) in [
        ("set_volume", "percent", "300", "20"),
        ("wifi", "on", "maybe", "false"),
        ("mute", "on", "", "on"),
        ("media", "button", "eject", "next"),
    ] {
        assert!(told(tool, name, bad).is_some(), "{tool} {bad}");
        assert_eq!(told(tool, name, good), None, "{tool} {good}");
    }
    assert_eq!(told("lock", "x", ""), None);
}

#[test]
fn a_setting_is_asked_about_with_its_panel_and_its_value_as_it_is_kept() {
    let subject = |key: &str, value: SettingValue| {
        let setting = Setting {
            panel: "appearance".into(),
            item: item(key, ItemKind::Toggle),
            value,
        };
        setting.subject()
    };
    let theme = subject("appearance.theme", SettingValue::Text("light".into()));
    let args = [
        ("key", "appearance.theme"),
        ("value", "light"),
        ("panel", "appearance"),
    ];
    assert_eq!(theme, ActionSubject::new("setting_set", &args));
    let switch = subject("bar.autohide", SettingValue::Flag(true));
    assert_eq!(switch.args[1], ("on".to_owned(), "true".to_owned()));
}

/// What a flow may use: what changes something, and what tells the person something.
#[test]
fn a_flow_takes_no_step_only_a_model_would_read() {
    let fits = |tool: &str| flows::fits(tools::find(tool).unwrap());
    for tool in ["setting_set", "mute", "battery", "send_text", "open_app"] {
        assert!(fits(tool), "{tool}");
    }
    for tool in [
        "settings_list",
        "file_read",
        "see_screen",
        "code_write",
        "flow_run",
    ] {
        assert!(!fits(tool), "{tool}");
    }
    for tool in flows::TELLING {
        assert!(fits(tool), "{tool}");
    }
}

/// Every step the person may be asked to agree to has its sentence in every language.
#[test]
fn every_step_of_a_flow_has_its_words() {
    for tool in tools::TOOLS.iter().filter(|tool| flows::fits(tool)) {
        for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
            let key = format!("agent.action.{} = ", tool.name);
            let there = catalogue.lines().any(|line| line.starts_with(&key));
            assert!(there, "{lang} {key}");
        }
    }
}
