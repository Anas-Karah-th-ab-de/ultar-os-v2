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
        "try_ipv4",
        "keep_ipv4",
        "revert_ipv4",
    ] {
        assert!(policy.may_call(&settings, "net", m), "{m}");
        assert!(!policy.may_call(&id("app.acme.notes"), "net", m), "{m}");
    }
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
