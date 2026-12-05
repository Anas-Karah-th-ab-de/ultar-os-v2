//! Checks the bus policy shipped in `rootfs/etc/ultar/bus-policy.toml` against the
//! real parser: each identity gets what it needs and nothing beyond that.

use crate::service_files_tests::etc;
use ultar_bus::{Identity, Pattern, Policy};

/// The shipped bus policy.
fn policy() -> Policy {
    Policy::load(&etc().join("bus-policy.toml")).unwrap()
}

fn id(name: &str) -> Identity {
    Identity::new(name).unwrap()
}

#[test]
fn the_policy_grants_each_identity_exactly_what_it_needs() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let (logd, settingsd, devd, admin) = (
        id("system.logd"),
        id("system.settingsd"),
        id("system.devd"),
        id("system.admin"),
    );
    // What each service needs.
    assert!(policy.may_register(&logd, "log"));
    assert!(policy.may_register(&settingsd, "settings"));
    assert!(policy.may_register(&devd, "devices"));
    for name in [
        "settings.changed",
        "settings.pending",
        "settings.pending_resolved",
        "settings.store_report",
    ] {
        assert!(policy.may_publish(&settingsd, name), "{name}");
    }
    assert!(policy.may_subscribe(&settingsd, &topic("devices.capabilities")));
    for name in ["devices.capabilities", "devices.driver_state"] {
        assert!(policy.may_publish(&devd, name), "{name}");
    }
    for (service, method) in [
        ("settings", "set"),
        ("settings", "admin"),
        ("devices", "switch"),
        ("devices", "admin"),
        ("log", "query"),
        ("log", "read_all"),
    ] {
        assert!(
            policy.may_call(&admin, service, method),
            "{service}.{method}"
        );
    }
}

#[test]
fn the_policy_grants_the_services_nothing_beyond_that() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let (logd, settingsd, devd, admin) = (
        id("system.logd"),
        id("system.settingsd"),
        id("system.devd"),
        id("system.admin"),
    );
    for service in [&logd, &settingsd, &devd] {
        for name in ["log", "settings", "devices", "notify"] {
            let own = (service == &logd && name == "log")
                || (service == &settingsd && name == "settings")
                || (service == &devd && name == "devices");
            assert_eq!(policy.may_register(service, name), own, "{service} {name}");
        }
        for (target, method) in [
            ("settings", "set"),
            ("devices", "switch"),
            ("log", "read_all"),
            ("devices", "admin"),
            ("settings", "admin"),
        ] {
            assert!(
                !policy.may_call(service, target, method),
                "{service} {target}.{method}"
            );
        }
    }
    assert!(!policy.may_publish(&logd, "settings.changed"));
    assert!(!policy.may_publish(&settingsd, "devices.capabilities"));
    assert!(!policy.may_publish(&devd, "settings.changed"));
    assert!(!policy.may_publish(&devd, "devices.other"));
    assert!(!policy.may_subscribe(&devd, &topic("settings.changed")));
    assert!(!policy.may_subscribe(&settingsd, &topic("devices.*")));
    assert!(!policy.may_register(&admin, "settings"));
    assert!(!policy.may_publish(&admin, "settings.changed"));
    // Default deny: an identity without rule may do nothing.
    for stranger in [id("app.phone"), id("system.busd"), id("system")] {
        assert!(!policy.may_call(&stranger, "settings", "get"));
        assert!(!policy.may_call(&stranger, "log", "query"));
        assert!(!policy.may_subscribe(&stranger, &topic("settings.changed")));
        assert!(!policy.may_register(&stranger, "log"));
    }
}

/// Apps: each app id gets exactly what its pages need; an app without a rule only `app.*`.
#[test]
fn each_app_gets_what_its_pages_need() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let settings = id("app.settings");
    for (service, method) in [
        ("settings", "list"),
        ("settings", "set"),
        ("display", "identify"),
        ("account", "status"),
        ("devices", "list"),
    ] {
        assert!(
            policy.may_call(&settings, service, method),
            "{service}.{method}"
        );
    }
    for name in [
        "settings.changed",
        "net.state",
        "bluetooth.state",
        "audio.state",
        "display.outputs",
        "power.state",
    ] {
        assert!(policy.may_subscribe(&settings, &topic(name)), "{name}");
    }
    let files = id("app.files");
    assert!(policy.may_call(&files, "launcher", "start"));
    assert!(policy.may_subscribe(&files, &topic("volumes.state")));
    // a place is chosen in Files, never typed: Settings starts the picker and hears the
    // answer, which only Files may give (docs/integration/file-picker.md)
    assert!(policy.may_call(&settings, "launcher", "start"));
    assert!(policy.may_subscribe(&settings, &topic("files.picked")));
    assert!(policy.may_publish(&files, "files.picked"));
    assert!(!policy.may_publish(&settings, "files.picked"));
    let stranger = id("app.some-store-app");
    assert!(policy.may_call(&stranger, "notify", "post"));
    assert!(!policy.may_publish(&stranger, "files.picked"));
    // the picture viewer reads the text of its picture; nobody else among the apps does
    assert!(policy.may_call(&id("app.images"), "ocr", "read"));
    // the drives app may format; an app that only looks at pictures may not
    assert!(policy.may_call(&id("app.disks"), "volumes", "format"));
    assert!(!policy.may_call(&id("app.images"), "volumes", "format"));
    assert!(!policy.may_call(&stranger, "ocr", "read"));
    assert!(!policy.may_call(&files, "ocr", "read"));
    assert!(!policy.may_subscribe(&stranger, &topic("files.picked")));
}

#[test]
fn no_app_gets_more_than_its_pages_need() {
    let policy = policy();
    let (settings, files, stranger) = (
        id("app.settings"),
        id("app.files"),
        id("app.some-store-app"),
    );
    for app in [
        &settings,
        &files,
        &stranger,
        &id("app.store"),
        &id("app.phone"),
    ] {
        for (service, method) in [
            ("settings", "admin"),
            ("devices", "admin"),
            ("launcher", "admin"),
            ("auth", "verify"),
            ("auth", "admin"),
            ("log", "query"),
            ("init", "control"),
            ("sysdialog", "permission"),
            ("lock", "lock"),
        ] {
            assert!(
                !policy.may_call(app, service, method),
                "{app} {service}.{method}"
            );
        }
        assert!(!policy.may_register(app, "launcher"), "{app}");
        assert!(!policy.may_register(app, "settings"), "{app}");
        assert!(!policy.may_publish(app, "settings.changed"), "{app}");
    }
    for (service, method) in [
        ("settings", "list"),
        ("settings", "set"),
        ("launcher", "start"),
        ("call", "dial"),
        ("net", "join"),
        ("account", "sign_in"),
    ] {
        assert!(
            !policy.may_call(&stranger, service, method),
            "{service}.{method}"
        );
    }
    assert!(!policy.may_call(&files, "settings", "set"));
    assert!(!policy.may_call(&settings, "launcher", "install"));
    assert!(!policy.may_call(&settings, "call", "dial"));
}

#[test]
fn the_service_manager_offers_init_and_only_the_administrator_steers_it() {
    let policy = policy();
    let init = id("system.init");
    assert!(policy.may_register(&init, "init"));
    for other in ["log", "settings", "devices", "update"] {
        assert!(!policy.may_register(&init, other), "{other}");
    }
    let admin = id("system.admin");
    for method in ["status", "control", "admin"] {
        assert!(policy.may_call(&admin, "init", method), "{method}");
    }
    for identity in [
        "app.phone",
        "system.settingsd",
        "system.devd",
        "system.logd",
        "system.init",
    ] {
        assert!(
            !policy.may_call(&id(identity), "init", "status"),
            "{identity}"
        );
        assert!(
            !policy.may_call(&id(identity), "init", "admin"),
            "{identity}"
        );
    }
}

/// Apps from other systems (ultar-foreign): the service may register unsigned
/// `app.foreign` apps with the launcher and ask for an administrator, nothing more.
#[test]
fn the_foreign_service_gets_exactly_its_part() {
    let policy = policy();
    let foreign = id("system.foreign");
    assert!(policy.may_register(&foreign, "foreign"));
    for name in ["foreign.progress", "foreign.changed"] {
        assert!(policy.may_publish(&foreign, name), "{name}");
    }
    for (service, method) in [
        ("launcher", "install_foreign"),
        ("launcher", "uninstall"),
        ("launcher", "foreign"),
        ("sysdialog", "authenticate"),
    ] {
        assert!(
            policy.may_call(&foreign, service, method),
            "{service}.{method}"
        );
    }
    // never the signed path, the administrator's right or a grant
    for (service, method) in [
        ("launcher", "install"),
        ("launcher", "admin"),
        ("launcher", "grant"),
        ("launcher", "start"),
        ("settings", "set"),
        ("net", "connect"),
    ] {
        assert!(
            !policy.may_call(&foreign, service, method),
            "{service}.{method}"
        );
    }
    assert!(!policy.may_register(&foreign, "launcher"));
    assert!(!policy.may_publish(&foreign, "launcher.changed"));
    // only the foreign service holds launcher.foreign and launcher.install_foreign
    // (besides the administrator's tools, which hold launcher.*)
    for other in [
        "system.shell",
        "system.launcher",
        "system.updated",
        "app.store",
        "app.files",
        "app.settings",
    ] {
        let other = id(other);
        assert!(!policy.may_call(&other, "launcher", "foreign"), "{other}");
        assert!(
            !policy.may_call(&other, "launcher", "install_foreign"),
            "{other}"
        );
        assert!(!policy.may_register(&other, "foreign"), "{other}");
    }
}

/// The camera service for apps from other systems: it learns who is allowed and offers one
/// call, which only the service that asked the person may make. Nobody else learns who
/// was allowed the camera.
#[test]
fn the_camera_service_gets_exactly_its_part() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let camerad = id("system.camerad");
    assert!(policy.may_register(&camerad, "camera"));
    assert!(policy.may_call(&camerad, "launcher", "list"));
    assert!(policy.may_call(&camerad, "foreign", "cameras"));
    assert!(policy.may_subscribe(&camerad, &topic("foreign.changed")));
    for (service, method) in [
        ("foreign", "microphones"),
        ("foreign", "set_android"),
        ("foreign", "list"),
        ("launcher", "start"),
        ("launcher", "grant"),
        ("audio", "capture"),
        ("settings", "get"),
        ("notify", "post"),
    ] {
        assert!(
            !policy.may_call(&camerad, service, method),
            "{service}.{method}"
        );
    }
    assert!(!policy.may_publish(&camerad, "foreign.changed"));
    assert!(!policy.may_subscribe(&camerad, &topic("foreign.progress")));
    assert!(policy.may_call(&id("system.foreign"), "camera", "prepare"));
    for other in [
        "system.shell",
        "system.audiod",
        "system.mesh",
        "app.settings",
        "app.files",
        "app.store",
        "app.foreign",
    ] {
        let other = id(other);
        assert!(!policy.may_call(&other, "camera", "prepare"), "{other}");
        assert!(!policy.may_call(&other, "foreign", "cameras"), "{other}");
        assert!(!policy.may_register(&other, "camera"), "{other}");
    }
}

/// The Store installs and removes only as the Store (`launcher.store`: the launcher asks an
/// administrator first, OFFEN-PLAN 2.11), never as an administrator; `launcher.admin` is the
/// administrator's tools' alone, and only the launcher asks the system dialog for it.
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

/// The installer frees what the launcher itself left behind and follows an installation;
/// the shell and Settings do neither, and only the launcher publishes the steps.
#[test]
fn only_the_store_frees_through_the_launcher_and_follows_an_installation() {
    let policy = policy();
    let store = id("app.store");
    for method in ["free_items", "free"] {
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
fn only_the_launcher_hears_which_apps_show_a_window_or_hold_a_stream() {
    let policy = policy();
    let text = std::fs::read_to_string(etc().join("bus-policy.toml")).unwrap();
    let named = |line: &str| Identity::new(line.strip_prefix("identity")?.split('"').nth(1)?).ok();
    let mut all: Vec<Identity> = text.lines().filter_map(named).collect();
    all.extend(["app.acme.notes", "app.foreign.x", "nobody"].map(id));
    assert!(all.len() > 50, "the identities of the file were found");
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

/// The Files app may only inspect and start an installation, Settings may manage the apps;
/// no other app reaches the foreign service.
#[test]
fn the_callers_of_the_foreign_service_get_exactly_their_part() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let files = id("app.files");
    assert!(policy.may_call(&files, "foreign", "inspect"));
    assert!(policy.may_call(&files, "foreign", "install"));
    assert!(policy.may_subscribe(&files, &topic("foreign.progress")));
    for method in ["remove", "set_choices", "runtime_update"] {
        assert!(!policy.may_call(&files, "foreign", method), "{method}");
    }
    let settings = id("app.settings");
    for method in [
        "list",
        "set_choices",
        "remove",
        "runtime_state",
        "runtime_update",
    ] {
        assert!(policy.may_call(&settings, "foreign", method), "{method}");
    }
    // the Store hands a downloaded runtime component to the service and follows that job:
    // the area's state, the update, the progress – nothing else
    let store = id("app.store");
    for method in ["runtime_state", "runtime_update"] {
        assert!(policy.may_call(&store, "foreign", method), "{method}");
    }
    assert!(policy.may_subscribe(&store, &topic("foreign.progress")));
    for method in [
        "inspect",
        "install",
        "list",
        "remove",
        "set_choices",
        "set_android",
    ] {
        assert!(!policy.may_call(&store, "foreign", method), "{method}");
    }
    assert!(!policy.may_subscribe(&store, &topic("foreign.changed")));
    for stranger in ["app.some-store-app", "app.foreign.mousepad", "app.phone"] {
        let stranger = id(stranger);
        for method in ["inspect", "install", "list", "remove", "set_choices"] {
            assert!(
                !policy.may_call(&stranger, "foreign", method),
                "{stranger} {method}"
            );
        }
        assert!(!policy.may_subscribe(&stranger, &topic("foreign.progress")));
    }
}

/// The contacts service: personal data behind an identity of its own. It offers `contacts`,
/// publishes that something changed and calls nobody; the phone app reads and writes, the
/// service for apps from other systems only lists. The calendar service, which once shared
/// its identity, has no part in it.
#[test]
fn the_contacts_service_gets_exactly_its_part() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let contactsd = id("system.contactsd");
    assert!(policy.may_register(&contactsd, "contacts"));
    assert!(policy.may_publish(&contactsd, "contacts.changed"));
    assert!(policy.may_subscribe(&contactsd, &topic("session.state")));
    assert!(!policy.may_register(&contactsd, "calendar"));
    assert!(!policy.may_publish(&contactsd, "calendar.changed"));
    for (service, method) in [
        ("calendar", "day"),
        ("launcher", "list"),
        ("settings", "get"),
        ("notify", "post"),
        ("foreign", "list"),
    ] {
        assert!(
            !policy.may_call(&contactsd, service, method),
            "{service}.{method}"
        );
    }
    let methods = ["list", "get", "add", "update", "remove"];
    let phone = id("app.phone");
    for method in methods {
        assert!(policy.may_call(&phone, "contacts", method), "{method}");
    }
    assert!(policy.may_subscribe(&phone, &topic("contacts.changed")));
    let foreign = id("system.foreign");
    assert!(policy.may_call(&foreign, "contacts", "list"));
    for method in ["get", "add", "update", "remove"] {
        assert!(!policy.may_call(&foreign, "contacts", method), "{method}");
    }
    assert!(!policy.may_subscribe(&foreign, &topic("contacts.changed")));
    for other in [
        "system.calendard",
        "system.camerad",
        "system.shell",
        "system.mesh",
        "system.agentd",
        "app.calendar",
        "app.settings",
        "app.store",
        "app.foreign",
    ] {
        let other = id(other);
        assert!(!policy.may_register(&other, "contacts"), "{other}");
        assert!(!policy.may_publish(&other, "contacts.changed"), "{other}");
        assert!(
            !policy.may_subscribe(&other, &topic("contacts.changed")),
            "{other}"
        );
        for method in methods {
            assert!(!policy.may_call(&other, "contacts", method), "{other}");
        }
    }
}

/// The person's documents: the office suite offers `office` from its cell and gets nothing
/// else new – beyond that it has only what every app has.
#[test]
fn the_office_service_gets_exactly_its_part() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let office = id("app.office-suite");
    assert!(policy.may_register(&office, "office"));
    // nothing beyond what every app has
    for name in ["agent", "launcher", "settings", "sysdialog", "files", "ocr"] {
        assert!(!policy.may_register(&office, name), "{name}");
    }
    for (service, method) in [
        ("office", "read"),
        ("office", "change"),
        ("office", "tools"),
        ("agent", "ask"),
        ("launcher", "start"),
        ("launcher", "list"),
        ("settings", "get"),
        ("settings", "set"),
        ("sysdialog", "authenticate"),
        ("sysdialog", "permission"),
        ("llm", "complete"),
        ("capture", "screenshot"),
        ("volumes", "eject"),
        ("power", "off"),
    ] {
        assert!(
            !policy.may_call(&office, service, method),
            "{service}.{method}"
        );
    }
    for name in [
        "office.state",
        "agent.reach",
        "settings.changed",
        "notify.posted",
    ] {
        assert!(!policy.may_publish(&office, name), "{name}");
    }
    for name in [
        "agent.activity",
        "agent.progress",
        "settings.changed",
        "session.state",
    ] {
        assert!(!policy.may_subscribe(&office, &topic(name)), "{name}");
    }
    // what every app may do is all it has besides
    let any_app = id("app.some-other");
    for (service, method) in [
        ("notify", "post"),
        ("update", "status"),
        ("mesh", "set_activity"),
    ] {
        assert_eq!(
            policy.may_call(&office, service, method),
            policy.may_call(&any_app, service, method),
            "{service}.{method}"
        );
    }
}

/// The callers of the office service: the helper calls exactly its three methods; nobody else
/// registers the service or calls it.
#[test]
fn the_helper_and_nobody_else_calls_the_office_service() {
    let policy = policy();
    let helper = id("system.agentd");
    for method in ["tools", "read", "change"] {
        assert!(policy.may_call(&helper, "office", method), "{method}");
    }
    for method in ["admin", "system", "write", "open", "export", "shutdown"] {
        assert!(!policy.may_call(&helper, "office", method), "{method}");
    }
    assert!(!policy.may_register(&helper, "office"));

    for other in [
        "system.shell",
        "system.admin",
        "system.launcher",
        "system.mesh",
        "system.voiced",
        "system.captured",
        "system.foreign",
        "app.settings",
        "app.files",
        "app.store",
        "app.browser",
        "app.foreign",
        "app.some-other",
        "app.km-code-craft.appbuilder",
    ] {
        let other = id(other);
        assert!(!policy.may_register(&other, "office"), "{other}");
        for method in ["tools", "read", "change"] {
            assert!(
                !policy.may_call(&other, "office", method),
                "{other} {method}"
            );
        }
    }
}

#[test]
fn open_files_come_from_the_launcher_alone_and_only_with_four_answers() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let launcher = id("system.launcher");
    for answer in ["file_send", "file_receive", "pick", "save_begin"] {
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
    ] {
        assert!(
            !policy.may_pass_fd(&launcher, "launcher", answer),
            "{answer}"
        );
    }
    assert!(policy.may_subscribe(&launcher, &topic("files.picked")));
    // nobody else hands a descriptor to anybody with these (what an app may hand to the
    // launcher as the proof of its file is the next test but one)
    let others = [
        "system.mesh",
        "system.shell",
        "system.agentd",
        "app.files",
        "app.editor",
        "app.settings",
        "app.stranger",
    ];
    for other in others {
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
        for other in &others[1..] {
            assert!(
                !policy.may_call(&id(other), "launcher", call),
                "{other} {call}"
            );
        }
    }
    for app in ["app.editor", "app.doc", "app.sheet", "app.pdf"] {
        assert!(policy.may_call(&id(app), "launcher", "pick"), "{app}");
    }
    for other in [
        "system.mesh",
        "system.agentd",
        "app.settings",
        "app.files",
        "app.images",
        "app.media",
        "app.stranger",
    ] {
        assert!(!policy.may_call(&id(other), "launcher", "pick"), "{other}");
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
    for app in ["app.editor", "app.doc", "app.sheet"] {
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
    // the reader offers what it shows; it saves nothing
    let pdf = id("app.pdf");
    assert!(policy.may_call(&pdf, "launcher", "file_offer"));
    assert!(policy.may_pass_fd(&pdf, "launcher", "file_offer"));
    for call in ["file_discard", "save_begin", "save_end"] {
        assert!(!policy.may_call(&pdf, "launcher", call), "{call}");
        assert!(!policy.may_pass_fd(&pdf, "launcher", call), "{call}");
    }
    for other in [
        "system.mesh",
        "system.shell",
        "system.agentd",
        "app.files",
        "app.images",
        "app.media",
        "app.settings",
        "app.stranger",
    ] {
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
