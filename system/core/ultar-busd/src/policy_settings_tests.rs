//! The parts of the bus policy that Settings' Wi-Fi, Network, Sound and mobile pages need:
//! the microphone's level and the mobile line's summary reach Settings and the shell only,
//! the call data of the modem still reaches nobody but the call service.

use crate::service_files_tests::etc;
use ultar_bus::{Identity, Pattern, Policy};

fn policy() -> Policy {
    Policy::load(&etc().join("bus-policy.toml")).unwrap()
}

fn id(name: &str) -> Identity {
    Identity::new(name).unwrap()
}

fn identities() -> Vec<Identity> {
    let text = std::fs::read_to_string(etc().join("bus-policy.toml")).unwrap();
    let named = |line: &str| Identity::new(line.strip_prefix("identity")?.split('"').nth(1)?).ok();
    let mut all: Vec<Identity> = text.lines().filter_map(named).collect();
    all.extend(["app.acme.notes", "app.foreign.x", "nobody"].map(id));
    all
}

/// `topic` is heard by exactly `readers` and sent by `sender` alone.
fn only(policy: &Policy, topic: &str, sender: &str, readers: &[&str]) {
    let pattern = Pattern::parse(topic).unwrap();
    for who in identities() {
        let reads = readers.contains(&who.as_str());
        assert_eq!(policy.may_subscribe(&who, &pattern), reads, "{who} {topic}");
        let sends = who.as_str() == sender;
        assert_eq!(policy.may_publish(&who, topic), sends, "{who} {topic}");
    }
}

#[test]
fn the_level_and_the_mobile_summary_reach_settings_and_the_shell_only() {
    let policy = policy();
    only(
        &policy,
        "audio.level",
        "system.audiod",
        &["app.settings", "system.shell"],
    );
    only(
        &policy,
        "modem.summary",
        "system.ril",
        &["app.settings", "system.shell"],
    );
    only(&policy, "net.ipv4_trial", "system.netd", &["app.settings"]);
    only(&policy, "net.ipv6", "system.netd", &["app.settings"]);
    let settings = id("app.settings");
    assert!(!policy.may_subscribe(&settings, &Pattern::parse("modem.state").unwrap()));
    assert!(!policy.may_subscribe(&settings, &Pattern::parse("call.state").unwrap()));
    for m in ["app_streams", "set_app_volume", "watch_level"] {
        assert!(policy.may_call(&settings, "audio", m), "{m}");
        assert!(!policy.may_call(&id("app.acme.notes"), "audio", m), "{m}");
    }
    assert!(policy.may_call(&id("system.shell"), "audio", "watch_level"));
    for m in [
        "join_hidden",
        "saved",
        "set_auto_connect",
        "rules",
        "set_rule",
        "try_ipv4",
        "keep_ipv4",
        "revert_ipv4",
        "set_ipv6",
    ] {
        assert!(policy.may_call(&settings, "net", m), "{m}");
        assert!(!policy.may_call(&id("app.acme.notes"), "net", m), "{m}");
    }
}

/// Whose own values are in effect (OFFEN-PLAN 1.6): the settings service follows the person in
/// front, and only the session service tells it.
#[test]
fn the_settings_service_follows_the_person_told_by_the_session_service_only() {
    let policy = policy();
    let settingsd = id("system.settingsd");
    assert!(policy.may_subscribe(&settingsd, &Pattern::parse("session.state").unwrap()));
    assert!(!policy.may_publish(&settingsd, "session.state"));
    assert!(policy.may_publish(&id("system.sessiond"), "session.state"));
    assert!(!policy.may_publish(&id("app.settings"), "session.state"));
}

/// The camera's microphone (OFFEN-PLAN 4.1c): only the camera app asks for it
/// (`audio.prepare_mic`), it never holds `audio.capture` itself (no microphone over the bus),
/// `app.camera.mic` says it may record at all, and only the sound service asks the person.
#[test]
fn only_the_camera_asks_for_the_microphone_and_never_records_over_the_bus() {
    let policy = policy();
    for who in identities() {
        let camera = who.as_str() == "app.camera";
        assert_eq!(
            policy.may_call(&who, "audio", "prepare_mic"),
            camera,
            "{who} prepare_mic"
        );
    }
    let camera = id("app.camera");
    assert!(!policy.may_call(&camera, "audio", "capture"));
    assert!(!policy.may_subscribe(&camera, &Pattern::parse("audio.mic").unwrap()));
    assert!(policy.may_call(&id("app.camera.mic"), "audio", "capture"));
    assert!(policy.may_call(&id("system.audiod"), "sysdialog", "permission"));
    // no other app gets a microphone rule of its own by this
    assert!(!policy.may_call(&id("app.acme.notes.mic"), "audio", "capture"));
}

#[test]
fn the_bluetooth_devices_and_their_battery_are_for_the_shell_and_settings_only() {
    // `bluetooth.devices` carries names, addresses and the battery level (4.2d)
    let policy = policy();
    for who in ["system.shell", "app.settings"] {
        assert!(policy.may_call(&id(who), "bluetooth", "devices"), "{who}");
    }
    for who in ["app.some-store-app", "app.browser", "system.netd"] {
        assert!(!policy.may_call(&id(who), "bluetooth", "devices"), "{who}");
    }
    // the number a person types goes only to the Bluetooth service: nobody else may ask
    assert!(policy.may_call(&id("system.btd"), "sysdialog", "bt_pair"));
    for who in ["app.some-store-app", "app.settings", "system.shell"] {
        assert!(!policy.may_call(&id(who), "sysdialog", "bt_pair"), "{who}");
    }
}

/// The camera "always" of a system app (OFFEN-PLAN 7.10a) is listed and taken back in Settings
/// only; an app never changes its own or another's answer.
#[test]
fn only_settings_takes_the_camera_back() {
    let policy = policy();
    for method in ["apps", "forget"] {
        assert!(policy.may_call(&id("app.settings"), "camera", method));
        for other in ["app.camera", "app.files", "system.shell", "system.agentd"] {
            assert!(!policy.may_call(&id(other), "camera", method), "{other}");
        }
    }
}

/// One service tells the settings which displays there are and arranges them; the shell asks
/// it (Super+P) and reads what it says (OFFEN-PLAN 4.15).
#[test]
fn only_the_display_service_reports_displays_and_the_shell_asks_it() {
    let policy = policy();
    for who in identities() {
        let reports = who.as_str() == "system.displayd";
        let may = policy.may_call(&who, "settings", "set_displays");
        // an administrator's identity holds the whole of `settings.*`
        let admin = policy.may_call(&who, "settings", "admin");
        assert!(may == reports || admin, "{who}");
    }
    let shell = id("system.shell");
    assert!(policy.may_call(&shell, "display", "apply"));
    let outputs = Pattern::parse("display.outputs").unwrap();
    assert!(policy.may_subscribe(&shell, &outputs));
}

/// Which network is for what, and which networks an app uses, is the person's word in Settings
/// (OFFEN-PLAN 8.2b): no app frees itself, none reads what others may.
#[test]
fn only_settings_makes_the_rules_for_networks_and_apps() {
    let policy = policy();
    let sharing = ["set_hotspot", "hotspot_password"];
    let rules = [
        "rules",
        "set_rule",
        "app_rules",
        "set_app_rule",
        "rates",
        "leave",
    ];
    for method in rules.into_iter().chain(sharing) {
        assert!(
            policy.may_call(&id("app.settings"), "net", method),
            "{method}"
        );
        for other in [
            "app.browser",
            "app.store",
            "app.any",
            "system.launcher",
            "system.agentd",
        ] {
            assert!(
                !policy.may_call(&id(other), "net", method),
                "{other} {method}"
            );
        }
    }
    let netd = id("system.netd");
    for topic in [
        "net.wifi",
        "net.wifi_cards",
        "net.ipv6",
        "net.wired_sign_in",
        "net.hotspot",
    ] {
        assert!(policy.may_publish(&netd, topic), "{topic}");
        assert!(!policy.may_publish(&id("app.settings"), topic), "{topic}");
        let read = Pattern::parse(topic).unwrap();
        assert!(policy.may_subscribe(&id("app.settings"), &read), "{topic}");
    }
}
