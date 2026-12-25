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

/// `security.state` is made of reports only their owners can make: the barrier (netd), the
/// updater's state (updated), the settings (settingsd); ultar-init follows them and is the
/// one that publishes the facts.
#[test]
fn the_facts_come_only_from_those_that_know() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    for (owner, what) in [
        ("system.netd", "net.firewall"),
        ("system.updated", "update.progress"),
        ("system.settingsd", "settings.changed"),
    ] {
        assert!(policy.may_publish(&id(owner), what), "{owner} {what}");
        assert!(
            policy.may_subscribe(&id("system.init"), &topic(what)),
            "{what}"
        );
        for other in [
            "system.shell",
            "system.agentd",
            "app.settings",
            "app.foreign",
        ] {
            assert!(!policy.may_publish(&id(other), what), "{other} {what}");
        }
    }
    assert!(policy.may_call(&id("system.init"), "settings", "get"));
    assert!(!policy.may_call(&id("system.init"), "settings", "set"));
    assert!(!policy.may_publish(&id("system.netd"), "security.state"));
}

/// The change history: only system services report to it (the launcher), settingsd offers
/// it, no app reports.
#[test]
fn only_system_services_report_to_the_history() {
    let policy = policy();
    assert!(policy.may_register(&id("system.settingsd"), "history"));
    assert!(policy.may_call(&id("system.launcher"), "history", "record"));
    for other in [
        "app.settings",
        "app.store",
        "app.foreign",
        "system.agentd",
        "app.files",
    ] {
        assert!(!policy.may_call(&id(other), "history", "record"), "{other}");
    }
}

/// The badge "Helper": only the helper names the app it operates; the shell follows.
#[test]
fn only_the_helper_names_the_app_it_operates() {
    let policy = policy();
    assert!(policy.may_publish(&id("system.agentd"), "agent.operating"));
    assert!(policy.may_subscribe(
        &id("system.shell"),
        &Pattern::parse("agent.operating").unwrap()
    ));
    for other in [
        "system.shell",
        "app.office-suite",
        "app.foreign",
        "app.settings",
    ] {
        assert!(
            !policy.may_publish(&id(other), "agent.operating"),
            "{other}"
        );
    }
}

/// S23: the camera app and a video call wake the camera service before they read its
/// pictures (`camera.prepare`); neither learns whom the person allowed the camera.
#[test]
fn the_camera_app_and_a_call_wake_the_camera_service() {
    let policy = policy();
    for who in ["app.camera", "system.calld"] {
        assert!(policy.may_call(&id(who), "camera", "prepare"), "{who}");
        assert!(!policy.may_call(&id(who), "foreign", "cameras"), "{who}");
        assert!(!policy.may_register(&id(who), "camera"), "{who}");
    }
}

/// OFFEN-PLAN 7.6: only the developer access's switch reports `ssh.state` and asks the system
/// dialog for it; only Settings may ask to change the key list; the helper and apps may not.
#[test]
fn only_the_switch_reports_ssh_and_only_settings_asks_for_keys() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let sshd = id("system.sshd");
    assert!(policy.may_register(&sshd, "ssh"));
    assert!(policy.may_publish(&sshd, "ssh.state"));
    assert!(policy.may_call(&sshd, "sysdialog", "authenticate"));
    assert!(policy.may_subscribe(&id("system.init"), &topic("ssh.state")));
    for method in ["keys", "add_key", "remove_key"] {
        assert!(
            policy.may_call(&id("app.settings"), "ssh", method),
            "{method}"
        );
    }
    for other in [
        "system.shell",
        "system.agentd",
        "app.files",
        "app.foreign",
        "app.browser",
    ] {
        let other = id(other);
        assert!(!policy.may_publish(&other, "ssh.state"), "{other}");
        assert!(!policy.may_call(&other, "ssh", "add_key"), "{other}");
        assert!(!policy.may_register(&other, "ssh"), "{other}");
    }
}

/// Only the camera app, the call service, the service for apps from other systems and apps made on
/// this device may wake the camera (OFFEN-PLAN 11.13); an app of another publisher may not, and
/// nothing else of the camera service is open to one made here.
#[test]
fn of_the_installed_apps_only_one_made_here_wakes_the_camera() {
    let policy = policy();
    let wakes = |who: &str| policy.may_call(&id(who), "camera", "prepare");
    for who in [
        "app.camera",
        "app.local.lager",
        "system.calld",
        "system.foreign",
    ] {
        assert!(wakes(who), "{who}");
    }
    for who in [
        "app.acme.scan",
        "app.local",
        "app.locale.x",
        "app.acme.local",
        "app.editor",
    ] {
        assert!(!wakes(who), "{who}");
    }
    let made = id("app.local.lager");
    for method in ["forget", "apps"] {
        assert!(!policy.may_call(&made, "camera", method), "{method}");
    }
    assert!(policy.may_call(&made, "launcher", "pick"));
    assert!(!policy.may_call(&made, "launcher", "start"));
}
