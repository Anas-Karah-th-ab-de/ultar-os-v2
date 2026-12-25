//! The bus policy of the office service: what it gets and who calls it. Split off from
//! `policy_tests.rs`; same parser, same policy file.

use crate::policy_tests::{id, policy};
use ultar_bus::Pattern;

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

/// The document it shows, offered for handing over to another device (OFFEN-PLAN 6.4), and no
/// more of the launcher's file calls.
#[test]
fn the_office_offers_its_document_and_sends_nothing_itself() {
    let policy = policy();
    let office = id("app.office-suite");
    assert!(policy.may_call(&office, "launcher", "file_offer"));
    assert!(policy.may_pass_fd(&office, "launcher", "file_offer"));
    for call in ["file_offer_arm", "file_send", "file_ticket", "files"] {
        assert!(!policy.may_call(&office, "launcher", call), "{call}");
    }
}

/// OFFEN-PLAN 5.5a: the helper searches the Store's catalogue; there is nothing else to call.
#[test]
fn only_the_helper_searches_the_stores_catalogue() {
    let policy = policy();
    let (helper, store) = (id("system.agentd"), id("app.store"));
    assert!(policy.may_register(&store, "store"));
    assert!(policy.may_call(&helper, "store", "search"));
    for method in ["install", "update", "remove", "system"] {
        assert!(!policy.may_call(&helper, "store", method), "{method}");
    }
    for other in ["system.shell", "app.files", "app.browser", "app.some-other"] {
        let other = id(other);
        assert!(!policy.may_call(&other, "store", "search"), "{other}");
        assert!(!policy.may_register(&other, "store"), "{other}");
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
