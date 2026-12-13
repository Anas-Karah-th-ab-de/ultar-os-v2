//! The helper's rules in the shipped policy: those that close SECURITY-AUDIT S-05 and S-13 (who
//! says whether the session is locked, who may take the helper's changes back) and its door to
//! the App-Builder.

use crate::policy_tests::{id, policy};
use ultar_bus::Pattern;

/// Whether the session is locked (`lock.state`, SECURITY-AUDIT S-05): only the lock screen
/// says it; the helper and voice control follow it. A paired device (the mesh), an app or the
/// shell cannot pretend that the session is unlocked.
#[test]
fn only_the_lock_screen_says_whether_the_session_is_locked() {
    let policy = policy();
    let topic = "lock.state";
    assert!(policy.may_publish(&id("system.lock"), topic));
    for other in [
        "system.mesh",
        "system.shell",
        "system.agentd",
        "system.voiced",
        "app.settings",
        "app.some-other",
    ] {
        assert!(!policy.may_publish(&id(other), topic), "{other}");
    }
    let pattern = Pattern::parse(topic).unwrap();
    for follower in ["system.agentd", "system.voiced"] {
        assert!(policy.may_subscribe(&id(follower), &pattern), "{follower}");
    }
    // the mesh asks the helper (as a request from outside, see ultar-agentd), never as the lock
    let mesh = id("system.mesh");
    assert!(policy.may_call(&mesh, "agent", "ask"));
    assert!(!policy.may_subscribe(&mesh, &pattern));
}

/// Taking back what the helper changed (`agent.undo`, SECURITY-AUDIT S-13): the person's own
/// surfaces only – never a paired device, voice control or an app.
#[test]
fn only_the_persons_own_surfaces_take_the_helpers_changes_back() {
    let policy = policy();
    for surface in ["system.shell", "app.settings"] {
        assert!(policy.may_call(&id(surface), "agent", "undo"), "{surface}");
    }
    for other in [
        "system.mesh",
        "system.voiced",
        "system.agentd",
        "app.some-other",
        "app.browser",
    ] {
        assert!(!policy.may_call(&id(other), "agent", "undo"), "{other}");
    }
}

/// The App-Builder's service (`appbuilder`): registered only by the App-Builder's cell,
/// called only by the helper – its seven methods and nothing else (apps from templates:
/// `app_templates`, `app_start`, `app_change`, `app_show`).
#[test]
fn only_the_helper_calls_the_app_builder() {
    let policy = policy();
    let helper = id("system.agentd");
    let builder = id("app.km-code-craft.appbuilder");
    assert!(policy.may_register(&builder, "appbuilder"));
    assert!(!policy.may_register(&helper, "appbuilder"));
    let methods = [
        "check_project",
        "build_package",
        "install_package",
        "app_templates",
        "app_start",
        "app_change",
        "app_show",
    ];
    for method in methods {
        assert!(policy.may_call(&helper, "appbuilder", method), "{method}");
        for other in ["app.some-other", "system.shell", "app.files"] {
            assert!(
                !policy.may_call(&id(other), "appbuilder", method),
                "{other} {method}"
            );
        }
    }
    assert!(!policy.may_call(&helper, "appbuilder", "sign"));
}

/// The Code-Werkstatt's service (`codewerk`): registered only by its cell, called only by the
/// helper, one method.
#[test]
fn only_the_helper_calls_the_workshop() {
    let policy = policy();
    let helper = id("system.agentd");
    let workshop = id("app.km-code-craft.codewerk");
    assert!(policy.may_register(&workshop, "codewerk"));
    assert!(!policy.may_register(&helper, "codewerk"));
    assert!(policy.may_call(&helper, "codewerk", "act"));
    for other in [
        "app.some-other",
        "system.shell",
        "app.km-code-craft.appbuilder",
        "app.km-code-craft.codewerk",
    ] {
        assert!(!policy.may_call(&id(other), "codewerk", "act"), "{other}");
    }
    assert!(!policy.may_call(&workshop, "launcher", "install"));
}
