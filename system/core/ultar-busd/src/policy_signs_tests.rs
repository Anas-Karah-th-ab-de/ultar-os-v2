//! The bus policy's part of "security made visible" (UI plan §3.3, rule R8), checked against
//! the shipped `rootfs/etc/ultar/bus-policy.toml` with the real parser.

use crate::service_files_tests::etc;
use ultar_bus::{Identity, Pattern, Policy};

fn policy() -> Policy {
    Policy::load(&etc().join("bus-policy.toml")).unwrap()
}

fn id(name: &str) -> Identity {
    Identity::new(name).unwrap()
}

/// Security made visible (rule R8): only the camera service reports who uses the camera,
/// only ultar-init what the start proved; the shell, the lock screen and Settings follow;
/// no app publishes either, and only Settings reads or undoes the change history.
#[test]
fn only_the_system_reports_what_the_signs_show() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    assert!(policy.may_publish(&id("system.camerad"), "sensor.camera"));
    assert!(policy.may_publish(&id("system.init"), "security.state"));
    for other in [
        "system.shell",
        "system.settingsd",
        "system.agentd",
        "app.settings",
        "app.foreign",
        "app.files",
    ] {
        let other = id(other);
        assert!(!policy.may_publish(&other, "sensor.camera"), "{other}");
        assert!(!policy.may_publish(&other, "security.state"), "{other}");
    }
    assert!(!policy.may_publish(&id("system.camerad"), "security.state"));
    for (who, what) in [
        ("system.shell", "sensor.camera"),
        ("system.shell", "security.state"),
        ("system.shell", "audio.mic_state"),
        ("system.shell", "mesh.view_state"),
        ("system.lock", "security.state"),
        ("app.settings", "security.state"),
    ] {
        assert!(policy.may_subscribe(&id(who), &topic(what)), "{who} {what}");
    }
    assert!(policy.may_call(&id("app.settings"), "settings", "history"));
    assert!(policy.may_call(&id("app.settings"), "settings", "undo"));
    for other in ["app.files", "app.foreign", "system.agentd"] {
        assert!(!policy.may_call(&id(other), "settings", "undo"), "{other}");
    }
}
