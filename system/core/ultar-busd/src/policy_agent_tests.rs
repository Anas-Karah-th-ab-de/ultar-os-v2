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

/// The words of an answer while the model writes it (`llm.piece`, OFFEN-PLAN 5.1b): only the
/// model's bridge publishes them, only the helper follows them and asks for them.
#[test]
fn only_the_helper_reads_an_answer_while_the_model_writes_it() {
    let policy = policy();
    let pattern = Pattern::parse("llm.piece").unwrap();
    assert!(policy.may_publish(&id("system.llmbus"), "llm.piece"));
    assert!(policy.may_subscribe(&id("system.agentd"), &pattern));
    assert!(policy.may_call(&id("system.agentd"), "llm", "complete_stream"));
    for other in [
        "system.mesh",
        "system.shell",
        "app.settings",
        "app.some-other",
    ] {
        assert!(!policy.may_subscribe(&id(other), &pattern), "{other}");
        assert!(!policy.may_publish(&id(other), "llm.piece"), "{other}");
        assert!(
            !policy.may_call(&id(other), "llm", "complete_stream"),
            "{other}"
        );
    }
    assert!(!policy.may_publish(&id("system.agentd"), "llm.piece"));
}

/// Removing a model pack (`model.remove`, OFFEN-PLAN 5.14a): Settings asks, as for an
/// installation (the service asks an administrator itself); the helper and apps cannot.
#[test]
fn only_settings_asks_to_remove_a_model_pack() {
    let policy = policy();
    assert!(policy.may_call(&id("app.settings"), "model", "remove"));
    for other in [
        "system.agentd",
        "system.mesh",
        "system.shell",
        "app.some-other",
    ] {
        assert!(!policy.may_call(&id(other), "model", "remove"), "{other}");
    }
}

/// What the person told the helper to keep (`agent.memory*`, OFFEN-PLAN 5.3a): only Settings
/// reads, changes and removes it – never a paired device, voice control, the shell or an app.
#[test]
fn only_settings_reads_and_changes_what_the_helper_keeps() {
    let policy = policy();
    let methods = ["memory", "memory_forget", "memory_edit"];
    for method in methods {
        assert!(
            policy.may_call(&id("app.settings"), "agent", method),
            "{method}"
        );
    }
    for other in [
        "system.mesh",
        "system.voiced",
        "system.agentd",
        "system.shell",
        "app.some-other",
        "app.browser",
    ] {
        for method in methods {
            assert!(
                !policy.may_call(&id(other), "agent", method),
                "{other} {method}"
            );
        }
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

/// The events that start the helper's flows (OFFEN-PLAN 5.10): the helper follows exactly
/// these and publishes none of them – it cannot make up a message, a drive or a received file.
#[test]
fn the_helper_follows_the_events_that_start_flows_and_makes_none() {
    let policy = policy();
    let agentd = id("system.agentd");
    for topic in [
        "notify.posted",
        "volumes.state",
        "folders.added",
        "mesh.state",
    ] {
        let pattern = Pattern::parse(topic).unwrap();
        assert!(policy.may_subscribe(&agentd, &pattern), "{topic}");
        assert!(!policy.may_publish(&agentd, topic), "{topic}");
    }
    // nothing else of the files or the notifications: no file events of the person's folders
    for topic in [
        "notify.invoked",
        "notify.dismissed",
        "files.picked",
        "mesh.received",
    ] {
        let pattern = Pattern::parse(topic).unwrap();
        assert!(!policy.may_subscribe(&agentd, &pattern), "{topic}");
    }
}

/// The routines page and the folder watch (OFFEN-PLAN 5.10): only Settings lists, keeps, switches
/// and deletes routines and asks for a folder to be watched; only the folder watch tells that
/// something is new, and only the helper hears it.
#[test]
fn only_settings_manages_routines_and_watched_folders() {
    let policy = policy();
    let settings = id("app.settings");
    for method in ["flows", "flow_put", "flow_switch", "flow_delete"] {
        assert!(policy.may_call(&settings, "agent", method), "{method}");
    }
    for method in ["watch", "unwatch"] {
        assert!(policy.may_call(&settings, "folders", method), "{method}");
    }
    for other in [
        "system.mesh",
        "system.voiced",
        "system.agentd",
        "system.shell",
        "app.some-other",
    ] {
        for method in ["flows", "flow_put", "flow_switch", "flow_delete"] {
            assert!(
                !policy.may_call(&id(other), "agent", method),
                "{other} {method}"
            );
        }
        assert!(!policy.may_call(&id(other), "folders", "watch"), "{other}");
    }
    assert!(policy.may_publish(&id("system.folderwatch"), "folders.added"));
    let added = Pattern::parse("folders.added").unwrap();
    for other in [
        "system.mesh",
        "system.shell",
        "app.settings",
        "app.some-other",
    ] {
        assert!(!policy.may_publish(&id(other), "folders.added"), "{other}");
        assert!(!policy.may_subscribe(&id(other), &added), "{other}");
    }
}

/// The device key signs a mesh channel only for the mesh (OFFEN-PLAN 6.3b).
#[test]
fn only_the_mesh_asks_for_a_channel_proof() {
    let policy = policy();
    assert!(policy.may_call(&id("system.mesh"), "account", "mesh_proof"));
    for other in [
        "system.agentd",
        "system.shell",
        "app.settings",
        "app.some-other",
        "system.voiced",
    ] {
        assert!(
            !policy.may_call(&id(other), "account", "mesh_proof"),
            "{other}"
        );
    }
}
