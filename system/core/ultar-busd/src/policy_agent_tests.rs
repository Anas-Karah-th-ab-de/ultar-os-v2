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
    // whose notes, words, flows and settings count is told by the session service alone (5.3a,
    // 1.6), whose values the settings are by the settings service
    for (told, by) in [
        ("session.state", "system.sessiond"),
        ("settings.person", "system.settingsd"),
    ] {
        let person = Pattern::parse(told).unwrap();
        assert!(
            policy.may_subscribe(&id("system.agentd"), &person),
            "{told}"
        );
        assert!(policy.may_publish(&id(by), told), "{told}");
        for other in ["system.agentd", "system.voiced", "system.shell"] {
            assert!(!policy.may_publish(&id(other), told), "{other} {told}");
        }
    }
    let person = Pattern::parse("session.state").unwrap();
    assert!(policy.may_subscribe(&id("system.voiced"), &person));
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

/// Installing and removing a model pack (OFFEN-PLAN 5.14b): only the person's own surfaces ask –
/// Settings › Assistant and the helper's sheet of the shell (board HelperModelSheet) –, never the
/// helper itself, a paired device or an app; the model-pack service asks the administrator in the
/// system dialog before anything is written or removed.
#[test]
fn only_the_persons_surfaces_ask_to_install_or_remove_a_model_pack() {
    let policy = policy();
    for surface in ["app.settings", "system.shell"] {
        for method in ["install", "remove"] {
            assert!(
                policy.may_call(&id(surface), "model", method),
                "{surface} {method}"
            );
        }
    }
    assert!(
        !policy.may_call(&id("system.shell"), "model", "scan"),
        "the shell does not scan"
    );
    for other in [
        "system.agentd",
        "system.mesh",
        "system.voiced",
        "app.some-other",
    ] {
        for method in ["install", "remove"] {
            assert!(
                !policy.may_call(&id(other), "model", method),
                "{other} {method}"
            );
        }
    }
}

/// "Ask the helper about this" (board ManualReader): only the handbook names a section, only
/// the shell hears it – no other app can put words in the helper's field.
#[test]
fn only_the_handbook_names_a_section_for_the_helper_and_only_the_shell_hears_it() {
    let policy = policy();
    assert!(policy.may_publish(&id("app.manual"), "shell.ask_about"));
    let topic = Pattern::parse("shell.ask_about").unwrap();
    assert!(policy.may_subscribe(&id("system.shell"), &topic));
    for other in ["app.settings", "app.files", "system.agentd", "system.mesh"] {
        assert!(
            !policy.may_publish(&id(other), "shell.ask_about"),
            "{other}"
        );
    }
    for other in ["app.files", "system.agentd", "system.mesh"] {
        assert!(!policy.may_subscribe(&id(other), &topic), "{other}");
    }
    // the handbook never asks the helper itself; the shell (desktop and phone: both connect
    // as `system.shell`) sends the question after the person's Enter or tap
    assert!(!policy.may_call(&id("app.manual"), "agent", "ask"));
    assert!(policy.may_call(&id("system.shell"), "agent", "ask"));
}

/// What the person told the helper to keep (`agent.memory*`, OFFEN-PLAN 5.3a): only Settings
/// reads, changes and removes it – never a paired device, voice control, the shell or an app.
#[test]
fn only_settings_reads_and_changes_what_the_helper_keeps() {
    let policy = policy();
    // the question before forgetting, in the system dialog: only Settings asks it
    assert!(policy.may_call(&id("app.settings"), "sysdialog", "memory_forget"));
    for other in [
        "system.agentd",
        "system.mesh",
        "system.voiced",
        "app.some-other",
    ] {
        assert!(
            !policy.may_call(&id(other), "sysdialog", "memory_forget"),
            "{other}"
        );
    }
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

/// What this device made is installed by the App-Builder alone (`launcher.install_made`, OFFEN-PLAN
/// 11.13; beside it only the administrator's tool, which may call everything), and that is its only
/// way to the launcher's installations.
#[test]
fn only_the_app_builder_installs_what_this_device_made() {
    let policy = policy();
    for who in crate::policy_launcher_tests::everyone() {
        let may = policy.may_call(&who, "launcher", "install_made");
        let does = ["app.km-code-craft.appbuilder", "system.admin"].contains(&who.as_str());
        assert_eq!(may, does, "{who}");
    }
    let builder = id("app.km-code-craft.appbuilder");
    for method in ["install", "uninstall", "rollback", "admin", "store"] {
        assert!(!policy.may_call(&builder, "launcher", method), "{method}");
    }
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

/// The actions of the document apps (OFFEN-PLAN 5.11): each app offers only the service of its
/// own name, the helper alone calls it, and only the methods of the contract – no `change` at the
/// PDF reader.
#[test]
fn the_helper_and_nobody_else_calls_the_actions_of_the_document_apps() {
    let policy = policy();
    let apps = ["pdf", "sheet", "doc"];
    for app in apps {
        for service in apps {
            let own = policy.may_register(&id(&format!("app.{app}")), service);
            assert_eq!(own, app == service, "{app} {service}");
        }
        for other in [
            "system.agentd",
            "system.shell",
            "app.files",
            "app.some-other",
        ] {
            assert!(!policy.may_register(&id(other), app), "{other} {app}");
        }
        let helper = id("system.agentd");
        assert!(policy.may_call(&helper, app, "look"));
        assert_eq!(policy.may_call(&helper, app, "change"), app != "pdf");
        assert_eq!(policy.may_call(&helper, app, "find"), app == "pdf");
        assert!(!policy.may_call(&helper, app, "anything"));
        for other in [
            "system.mesh",
            "system.shell",
            "system.voiced",
            "app.settings",
            "app.pdf",
            "app.sheet",
            "app.some-other",
        ] {
            for method in ["look", "change", "find"] {
                assert!(!policy.may_call(&id(other), app, method), "{other} {app}");
            }
        }
    }
}

/// OFFEN-PLAN 5.3c: only the browser offers looking up, only the helper asks for it.
#[test]
fn only_the_helper_has_the_browser_look_something_up() {
    let policy = policy();
    assert!(policy.may_register(&id("app.browser"), "web"));
    assert!(policy.may_call(&id("system.agentd"), "web", "lookup"));
    assert!(!policy.may_call(&id("system.agentd"), "web", "anything"));
    for other in [
        "system.mesh",
        "system.shell",
        "app.browser",
        "app.pdf",
        "app.x",
    ] {
        assert!(!policy.may_call(&id(other), "web", "lookup"), "{other}");
        let offers = policy.may_register(&id(other), "web");
        assert_eq!(offers, other == "app.browser", "{other}");
    }
}

/// The question without a password (`sysdialog.consent`) is the helper's alone: whatever needs an
/// administrator can never be asked the easier way.
#[test]
fn only_the_helper_asks_for_a_consent_without_a_password() {
    let policy = policy();
    for who in crate::policy_launcher_tests::everyone() {
        let may = policy.may_call(&who, "sysdialog", "consent");
        assert_eq!(may, who.as_str() == "system.agentd", "{who}");
    }
}

/// "Was that you?" (`sysdialog.owner`, the PIN of the person in front) is voice control's alone,
/// and nothing on the bus can tell voice control that the person confirmed (OFFEN-PLAN 5.6).
#[test]
fn only_voice_control_doubts_who_is_there_and_only_the_dialog_answers() {
    let policy = policy();
    for who in crate::policy_launcher_tests::everyone() {
        let may = policy.may_call(&who, "sysdialog", "owner");
        assert_eq!(may, who.as_str() == "system.voiced", "{who}");
    }
    // the dialog learns whose PIN it is
    let person = Pattern::parse("session.state").unwrap();
    assert!(policy.may_subscribe(&id("system.sysdialog"), &person));
}

/// "Your usual" (OFFEN-PLAN 5.3b): only the helper asks where the windows stand and has them put
/// somewhere, and only the shell answers.
#[test]
fn only_the_helper_asks_where_the_windows_stand() {
    let policy = policy();
    for who in crate::policy_launcher_tests::everyone() {
        for method in ["places", "arrange"] {
            let may = policy.may_call(&who, "shell", method);
            assert_eq!(may, who.as_str() == "system.agentd", "{who} {method}");
        }
        let offers = policy.may_register(&who, "shell");
        assert_eq!(offers, who.as_str() == "system.shell", "{who}");
    }
}

/// The sign that brings a window to the front (`shell.sign`): asked for by the helper, by the
/// remote control (it acts as the shell) and by the one app whose notification opens a window –
/// which gets it only right after the press (`ultar_shell_host::sign`). Nobody else asks.
#[test]
fn only_who_acts_for_the_person_asks_for_the_sign() {
    let policy = policy();
    for who in crate::policy_launcher_tests::everyone() {
        let may = policy.may_call(&who, "shell", "sign");
        let acts = ["system.agentd", "system.shell", "app.store"].contains(&who.as_str());
        assert_eq!(may, acts, "{who}");
    }
}

/// What the helper proposes by itself (OFFEN-PLAN 5.3b): it alone proposes, and only the shell
/// shows it and answers "Do it" – no app and no paired device can say yes for the person.
#[test]
fn only_the_shell_shows_and_answers_what_the_helper_proposes() {
    let policy = policy();
    let topic = "agent.suggestion";
    let pattern = Pattern::parse(topic).unwrap();
    for who in crate::policy_launcher_tests::everyone() {
        let (helper, shell) = (
            who.as_str() == "system.agentd",
            who.as_str() == "system.shell",
        );
        assert_eq!(policy.may_publish(&who, topic), helper, "{who}");
        assert_eq!(policy.may_subscribe(&who, &pattern), shell, "{who}");
        let answers = policy.may_call(&who, "agent", "suggestion_answer");
        assert_eq!(answers, shell, "{who}");
    }
}
