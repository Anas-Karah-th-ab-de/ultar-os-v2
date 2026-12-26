//! Checks the shipped bus policy around the launcher: who frees apps through it and hears their
//! windows and streams, and handing files over (`docs/archiv/integration/file-picker.md`): who gets an
//! open file from the launcher, who makes and redeems tickets, and how an app proves its file.
//! Split off from `policy_tests.rs`; same parser, same policy file.

use crate::policy_tests::{id, policy};
use crate::service_files_tests::etc;
use ultar_bus::{Identity, Pattern};

#[test]
fn only_the_store_frees_through_the_launcher_and_follows_an_installation() {
    let policy = policy();
    let store = id("app.store");
    for method in [
        "free_items",
        "free",
        "cache_items",
        "cache_free",
        "install_cancel",
    ] {
        assert!(policy.may_call(&store, "launcher", method), "{method}");
        for other in ["system.shell", "app.settings", "app.files"] {
            assert!(!policy.may_call(&id(other), "launcher", method), "{other}");
        }
    }
    let progress = Pattern::parse("launcher.progress").unwrap();
    assert!(policy.may_subscribe(&store, &progress));
    assert!(policy.may_publish(&id("system.launcher"), "launcher.progress"));
    assert!(!policy.may_publish(&store, "launcher.progress"));
    assert!(!policy.may_subscribe(&id("system.shell"), &progress));
}

#[test]
fn the_store_hears_what_the_installed_apps_are_called_and_what_their_data_takes() {
    let policy = policy();
    assert!(policy.may_call(&id("app.store"), "launcher", "about"));
    for other in ["app.files", "app.browser", "app.acme.notes", "nobody"] {
        assert!(!policy.may_call(&id(other), "launcher", "about"), "{other}");
    }
}

/// Every identity the policy names, and some it does not.
pub(crate) fn everyone() -> Vec<Identity> {
    let text = std::fs::read_to_string(etc().join("bus-policy.toml")).unwrap();
    let named = |line: &str| Identity::new(line.strip_prefix("identity")?.split('"').nth(1)?).ok();
    let mut all: Vec<Identity> = text.lines().filter_map(named).collect();
    all.extend(["app.acme.notes", "app.foreign.x", "nobody"].map(id));
    assert!(all.len() > 50, "the identities of the file were found");
    all
}

#[test]
fn only_the_launcher_hears_which_apps_show_a_window_or_hold_a_stream() {
    let (policy, all) = (policy(), everyone());
    let only = |topic: &str, sender: &str| {
        let pattern = Pattern::parse(topic).unwrap();
        for who in &all {
            let (launcher, sends) = (who.as_str() == "system.launcher", who.as_str() == sender);
            let hears = policy.may_subscribe(who, &pattern);
            assert_eq!(hears, launcher, "{who} {topic}");
            assert_eq!(policy.may_publish(who, topic), sends, "{who} {topic}");
        }
    };
    only("shell.windows", "system.shell");
    only("audio.streams", "system.audiod");
}

/// OFFEN-PLAN 11.24 (c): which files the person opens is for the shell's "Recent" alone.
#[test]
fn only_the_shell_hears_which_files_are_opened() {
    let policy = policy();
    let topic = Pattern::parse("launcher.file_used").unwrap();
    for who in everyone() {
        let hears = policy.may_subscribe(&who, &topic);
        assert_eq!(hears, who.as_str() == "system.shell", "{who}");
        let says = policy.may_publish(&who, "launcher.file_used");
        assert_eq!(says, who.as_str() == "system.launcher", "{who}");
    }
}

/// OFFEN-PLAN 1.6: whose files and app data are in place. A program that could say so would
/// open one person's files to another.
#[test]
fn only_the_session_service_says_whose_files_are_in_place() {
    let policy = policy();
    let wanted = Pattern::parse("launcher.person_wanted").unwrap();
    for who in everyone() {
        // the administrator at the command line holds launcher.* (root's own tool)
        let root = who.as_str() == "system.admin";
        for (caller, calls) in [
            (
                "system.sessiond",
                &["person_front", "person_end", "person_none", "session"][..],
            ),
            ("system.accountd", &["person_remove", "people"]),
        ] {
            for call in calls {
                let may = policy.may_call(&who, "launcher", call);
                assert_eq!(may, root || who.as_str() == caller, "{who} {call}");
            }
        }
        let launcher = who.as_str() == "system.launcher";
        assert_eq!(policy.may_publish(&who, "launcher.person_wanted"), launcher);
        let hears = policy.may_subscribe(&who, &wanted);
        assert_eq!(hears, who.as_str() == "system.sessiond", "{who}");
    }
}

/// OFFEN-PLAN 6.13 (b), 2.7: only the two apps that keep to one process take an address while they
/// run; only the launcher says that one waits.
#[test]
fn settings_and_the_browser_take_addresses_while_they_run_and_nobody_else() {
    let policy = policy();
    let topic = Pattern::parse("launcher.opening").unwrap();
    for (who, takes) in [
        ("app.settings", true),
        ("app.browser", true),
        ("app.camera", false),
        ("app.editor", false),
        ("app.acme.notes", false),
        ("system.mesh", false),
    ] {
        let id = id(who);
        assert_eq!(
            policy.may_call(&id, "launcher", "take_opening"),
            takes,
            "{who}"
        );
        assert_eq!(policy.may_subscribe(&id, &topic), takes, "{who}");
        assert!(!policy.may_publish(&id, "launcher.opening"), "{who}");
    }
    assert!(policy.may_publish(&id("system.launcher"), "launcher.opening"));
}

/// The Files app may only inspect and start an installation, Settings may manage the apps;
/// no other app reaches the foreign service.
#[test]
fn open_files_come_from_the_launcher_alone_and_only_with_four_answers() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let launcher = id("system.launcher");
    for answer in [
        "file_send",
        "file_receive",
        "pick",
        "save_begin",
        "place_open",
    ] {
        assert!(
            policy.may_pass_fd(&launcher, "launcher", answer),
            "{answer}"
        );
    }
    for answer in [
        "file_keep",
        "file_ticket",
        "pick_ticket",
        "file_offer",
        "file_offer_arm",
        "file_discard",
        "save_end",
        "choice",
        "start",
        "list",
        "job_run",
        "files",
        "place_list",
        "place_areas",
        "peer_ticket",
        "share_add",
    ] {
        assert!(
            !policy.may_pass_fd(&launcher, "launcher", answer),
            "{answer}"
        );
    }
    assert!(policy.may_subscribe(&launcher, &topic("files.picked")));
}

/// Who else may hand over or redeem a file through the launcher (nobody but the mesh).
const OTHERS: [&str; 7] = [
    "system.mesh",
    "system.shell",
    "system.agentd",
    "app.files",
    "app.editor",
    "app.settings",
    "app.stranger",
];

#[test]
fn only_the_mesh_redeems_and_only_apps_ask_the_picker() {
    let policy = policy();
    // nobody else hands a descriptor to anybody with these (what an app may hand to the
    // launcher as the proof of its file is the next test but one)
    for other in OTHERS {
        for (service, call) in [
            ("launcher", "file_send"),
            ("launcher", "pick"),
            ("mesh", "send_file"),
        ] {
            assert!(
                !policy.may_pass_fd(&id(other), service, call),
                "{other} {call}"
            );
        }
    }
    // redeeming a ticket and receiving: the mesh; a file the person chooses: the apps below
    for call in ["file_send", "file_receive", "file_keep", "files"] {
        assert!(
            policy.may_call(&id("system.mesh"), "launcher", call),
            "{call}"
        );
        for other in &OTHERS[1..] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
    }
    // the media player asks for a subtitle file ("Add a subtitle file…", board MediaVideo,
    // OFFEN-PLAN 9.7c): the picker, and nothing else of the launcher's file calls
    // – and since 24.12.2026 every app may ask (OFFEN-PLAN 9.2d): the launcher answers only one
    // whose signed manifest declares the call and that has a window (`tests/from_window.rs`)
    for app in ["app.editor", "app.media", "app.stranger", "app.acme.notes"] {
        assert!(policy.may_call(&id(app), "launcher", "pick"), "{app}");
        for call in ["file_offer", "file_ticket", "pick_ticket", "pick_place"] {
            let offers = ["app.editor", "app.media"].contains(&app) && call == "file_offer";
            assert_eq!(
                policy.may_call(&id(app), "launcher", call),
                offers,
                "{app} {call}"
            );
        }
    }
    for other in ["system.mesh", "system.agentd", "system.shell", "nobody"] {
        assert!(!policy.may_call(&id(other), "launcher", "pick"), "{other}");
    }
}

/// "Show in folder" of the browser's downloads: that one call and no start of an app.
#[test]
fn only_the_browser_has_files_shown_in_their_folder() {
    let policy = policy();
    let browser = id("app.browser");
    assert!(policy.may_call(&browser, "launcher", "show_file"));
    assert!(!policy.may_call(&browser, "launcher", "start"));
    for other in ["app.stranger", "app.media", "app.files", "system.shell"] {
        assert!(
            !policy.may_call(&id(other), "launcher", "show_file"),
            "{other}"
        );
    }
}

#[test]
fn a_ticket_for_sending_a_file_is_made_for_the_persons_choice_and_redeemed_by_the_mesh() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let everyone = [
        "system.mesh",
        "system.shell",
        "system.agentd",
        "app.files",
        "app.editor",
        "app.doc",
        "app.sheet",
        "app.pdf",
        "app.media",
        "app.settings",
        "app.stranger",
    ];
    let only = |service: &str, call: &str, holders: &[&str]| {
        for who in everyone {
            assert_eq!(
                policy.may_call(&id(who), service, call),
                holders.contains(&who),
                "{who} {service}.{call}"
            );
        }
    };
    // the Files window says what the person chose there, and nobody else does
    only("launcher", "file_ticket", &["app.files"]);
    only("launcher", "choice", &["app.files"]);
    // the helper has the person choose in the picker; it never holds the file
    only("launcher", "pick_ticket", &["system.agentd"]);
    assert!(!policy.may_call(&id("system.agentd"), "launcher", "pick"));
    // the mesh redeems and can make no ticket for itself
    only("launcher", "file_send", &["system.mesh"]);
    only("launcher", "files", &["system.mesh"]);
    // who may hand a ticket to the mesh
    assert!(policy.may_call(&id("app.files"), "mesh", "send_file"));
    assert!(policy.may_call(&id("system.agentd"), "mesh", "send_file"));
    for app in [
        "app.editor",
        "app.doc",
        "app.sheet",
        "app.pdf",
        "app.stranger",
    ] {
        assert!(!policy.may_call(&id(app), "mesh", "send_file"), "{app}");
    }
    assert!(policy.may_subscribe(&id("app.files"), &topic("mesh.state")));
    assert!(!policy.may_subscribe(&id("app.editor"), &topic("mesh.state")));
}

#[test]
fn an_app_proves_its_file_by_descriptor_and_only_the_shell_and_the_helper_let_it_go() {
    let policy = policy();
    let with_fd = ["file_offer", "file_discard", "save_begin"];
    // the PDF reader saves its changes into a new file the person chose ("save as")
    for app in ["app.editor", "app.doc", "app.sheet", "app.pdf"] {
        for call in ["file_offer", "file_discard", "save_begin", "save_end"] {
            assert!(policy.may_call(&id(app), "launcher", call), "{app} {call}");
        }
        for call in with_fd {
            assert!(
                policy.may_pass_fd(&id(app), "launcher", call),
                "{app} {call}"
            );
        }
        for (service, call) in [
            ("launcher", "save_end"),
            ("launcher", "pick"),
            ("launcher", "file_send"),
            ("mesh", "set_activity"),
            ("mesh", "send_file"),
        ] {
            assert!(!policy.may_pass_fd(&id(app), service, call), "{app} {call}");
        }
    }
    // every app saves into the file the person chose for it with its descriptor as the proof (the
    // launcher compares it with the files it remembers for this very app), and offers nothing
    for app in ["app.browser", "app.media", "app.stranger", "app.acme.notes"] {
        let app = id(app);
        for call in ["save_begin", "save_end", "file_discard"] {
            assert!(policy.may_call(&app, "launcher", call), "{app} {call}");
        }
        for call in ["save_begin", "file_discard"] {
            assert!(policy.may_pass_fd(&app, "launcher", call), "{app} {call}");
        }
        // (only the media player among them: what it plays goes on on another device)
        let plays = app == id("app.media");
        assert_eq!(policy.may_call(&app, "launcher", "file_offer"), plays);
        assert_eq!(policy.may_pass_fd(&app, "launcher", "file_offer"), plays);
        for call in ["save_end", "pick"] {
            assert!(!policy.may_pass_fd(&app, "launcher", call), "{app} {call}");
        }
    }
    for other in ["system.mesh", "system.shell", "system.agentd", "nobody"] {
        for call in ["file_offer", "file_discard", "save_begin", "save_end"] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
            assert!(
                !policy.may_pass_fd(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
    }
}

#[test]
fn only_the_shell_and_the_helper_arm_the_hand_over() {
    let policy = policy();
    // "the person asked to hand over": the shell's gesture, the helper on the person's word
    for who in ["system.shell", "system.agentd"] {
        assert!(
            policy.may_call(&id(who), "launcher", "file_offer_arm"),
            "{who}"
        );
    }
    for other in [
        "system.mesh",
        "app.files",
        "app.editor",
        "app.doc",
        "app.sheet",
        "app.pdf",
        "app.settings",
        "app.stranger",
    ] {
        assert!(
            !policy.may_call(&id(other), "launcher", "file_offer_arm"),
            "{other}"
        );
    }
}

#[test]
fn the_store_installs_only_after_a_question_and_only_the_administrator_holds_admin() {
    let policy = policy();
    let store = id("app.store");
    for method in [
        "install",
        "uninstall",
        "free_items",
        "free",
        "store",
        "list",
        "start",
    ] {
        assert!(policy.may_call(&store, "launcher", method), "{method}");
    }
    for method in [
        "admin",
        "foreign",
        "jobs",
        "files",
        "choice",
        "grant",
        "install_foreign",
    ] {
        assert!(!policy.may_call(&store, "launcher", method), "{method}");
    }
    assert!(!policy.may_call(&store, "sysdialog", "authenticate"));
    assert!(policy.may_call(&id("system.admin"), "launcher", "admin"));
    assert!(policy.may_call(&id("system.launcher"), "sysdialog", "authenticate"));
    // nobody else holds launcher.admin or launcher.store
    let text = std::fs::read_to_string(etc().join("bus-policy.toml")).unwrap();
    for (n, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("");
        assert!(
            !code.contains("\"launcher.admin\""),
            "line {}: {line}",
            n + 1
        );
    }
    for other in [
        "system.shell",
        "app.settings",
        "app.files",
        "app.km-code-craft.appbuilder",
        "system.foreign",
        "system.mesh",
    ] {
        let other = id(other);
        assert!(!policy.may_call(&other, "launcher", "admin"), "{other}");
        assert!(!policy.may_call(&other, "launcher", "store"), "{other}");
    }
}

/// The file broker (OFFEN-PLAN 9.5, B34): only Files reaches the separated areas and the shares,
/// only the mesh asks what is shared with a paired device, and only Files reads a paired device.
#[test]
fn only_files_reaches_the_areas_and_only_the_mesh_asks_for_a_device() {
    let policy = policy();
    let files = id("app.files");
    let calls = [
        "places",
        "place_areas",
        "place_list",
        "place_open",
        "place_unlock",
        "place_lock",
        "share_add",
        "share_list",
        "share_remove",
    ];
    for call in calls {
        assert!(policy.may_call(&files, "launcher", call), "{call}");
        for other in &OTHERS[..2] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
        for other in &OTHERS[4..] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
    }
    // Files speaks for the person's choice (share_add needs it besides `places`)
    assert!(policy.may_call(&files, "launcher", "choice"));
    for call in ["peer_list", "peer_ticket", "peer_gone"] {
        assert!(
            policy.may_call(&id("system.mesh"), "launcher", call),
            "{call}"
        );
        for other in &OTHERS[1..] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
    }
    for call in ["peer_list", "peer_fetch"] {
        assert!(policy.may_call(&files, "mesh", call), "{call}");
        // (the shell and Settings hold `mesh.*`; they are no app that reads files)
        for other in [
            "system.agentd",
            "app.editor",
            "app.stranger",
            "app.foreign.x",
        ] {
            assert!(!policy.may_call(&id(other), "mesh", call), "{other} {call}");
        }
    }
    // Files only receives the descriptor; it passes none with these calls
    assert!(!policy.may_pass_fd(&files, "launcher", "place_open"));
}
