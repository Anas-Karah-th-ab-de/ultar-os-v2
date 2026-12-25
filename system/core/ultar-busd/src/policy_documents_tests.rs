//! The bus policy of the services that handle the person's documents: signing (OFFEN-PLAN
//! 11.3) and printing (OFFEN-PLAN 11.20). Each gets its part and nothing beyond; only the PDF
//! reader may sign, only the apps with a print dialog may print.

use crate::policy_tests::{id, policy};
use ultar_bus::Pattern;

/// The signing service (OFFEN-PLAN 11.3): offers `docsign`, follows who is in front, asks the
/// system dialog and reads the shown names and the person's provider of time stamps – nothing
/// else. Only the PDF reader may ask it for a signature; no other app and no other service can,
/// and nobody else can offer `docsign`. Only the Settings app says that the provider is new.
#[test]
fn the_signing_service_gets_exactly_its_part() {
    let policy = policy();
    let topic = |name: &str| Pattern::parse(name).unwrap();
    let docsignd = id("system.docsignd");
    assert!(policy.may_register(&docsignd, "docsign"));
    assert!(policy.may_subscribe(&docsignd, &topic("session.state")));
    assert!(policy.may_call(&docsignd, "sysdialog", "doc_sign"));
    assert!(policy.may_call(&docsignd, "session", "users"));
    assert!(policy.may_call(&docsignd, "timestamp", "stamp"));
    assert!(policy.may_call(&docsignd, "settings", "get"));
    for (service, method) in [
        ("sysdialog", "authenticate"),
        ("sysdialog", "permission"),
        ("launcher", "list"),
        ("settings", "set"),
        ("contacts", "list"),
        ("net", "join"),
    ] {
        assert!(
            !policy.may_call(&docsignd, service, method),
            "{service}.{method}"
        );
    }
    assert!(policy.may_call(&id("app.pdf"), "docsign", "sign_pdf"));
    let anew = "forget_provider";
    assert!(policy.may_call(&id("app.settings"), "docsign", anew));
    assert!(!policy.may_call(&id("app.pdf"), "docsign", anew));
    for caller in [
        "app.settings",
        "app.doc",
        "app.editor",
        "app.files",
        "system.foreign",
        "system.mesh",
    ] {
        assert!(
            !policy.may_call(&id(caller), "docsign", "sign_pdf"),
            "{caller}"
        );
    }
    for other in [
        "system.contactsd",
        "system.foreign",
        "system.shell",
        "app.pdf",
    ] {
        assert!(!policy.may_register(&id(other), "docsign"), "{other}");
        assert!(
            !policy.may_call(&id(other), "sysdialog", "doc_sign"),
            "{other}"
        );
    }
}

/// The time stamp service (OFFEN-PLAN 11.3) has the way into the network: only the signing
/// service may ask it, and it reaches nobody on the bus.
#[test]
fn only_the_signing_service_asks_for_time_stamps() {
    let policy = policy();
    let stampd = id("system.stampd");
    assert!(policy.may_register(&stampd, "timestamp"));
    assert!(!policy.may_register(&stampd, "docsign"));
    for (service, method) in [
        ("docsign", "sign_pdf"),
        ("sysdialog", "doc_sign"),
        ("session", "users"),
        ("settings", "get"),
        ("launcher", "list"),
    ] {
        assert!(
            !policy.may_call(&stampd, service, method),
            "{service}.{method}"
        );
    }
    for caller in ["app.pdf", "app.doc", "system.shell", "system.printd"] {
        assert!(
            !policy.may_call(&id(caller), "timestamp", "stamp"),
            "{caller}"
        );
        assert!(!policy.may_register(&id(caller), "timestamp"), "{caller}");
    }
}

/// The print service (OFFEN-PLAN 11.20): offers `print` and asks the system dialog – nothing
/// else on the bus. Only the apps with a print dialog may print, and they may hand over a
/// descriptor only for the job's data; nobody else can offer `print` or ask the dialog's print
/// question.
#[test]
fn the_print_service_gets_exactly_its_part() {
    let policy = policy();
    let printd = id("system.printd");
    assert!(policy.may_register(&printd, "print"));
    assert!(policy.may_call(&printd, "sysdialog", "print"));
    assert!(policy.may_call(&printd, "settings", "get"));
    for (service, method) in [
        ("sysdialog", "authenticate"),
        ("sysdialog", "doc_sign"),
        ("launcher", "list"),
        ("launcher", "file_offer"),
        ("settings", "set"),
        ("session", "users"),
        ("net", "join"),
    ] {
        assert!(
            !policy.may_call(&printd, service, method),
            "{service}.{method}"
        );
    }
    let printing = ["pdf", "editor", "doc", "sheet", "images"].map(|n| format!("app.{n}"));
    for name in &printing {
        let app = id(name);
        for method in ["printers", "add", "remove", "print", "discover"] {
            assert!(policy.may_call(&app, "print", method), "{name} {method}");
        }
        assert!(policy.may_pass_fd(&app, "print", "print"), "{name}");
        assert!(!policy.may_pass_fd(&app, "print", "add"), "{name}");
        assert!(!policy.may_register(&app, "print"), "{name}");
    }
    for caller in [
        "app.files",
        "app.browser",
        "app.media",
        "app.camera",
        "app.settings",
        "system.foreign",
        "system.mesh",
    ] {
        assert!(!policy.may_call(&id(caller), "print", "print"), "{caller}");
        assert!(!policy.may_call(&id(caller), "print", "add"), "{caller}");
    }
    for other in [
        "system.docsignd",
        "system.foreign",
        "system.shell",
        "app.pdf",
    ] {
        assert!(!policy.may_register(&id(other), "print"), "{other}");
        assert!(
            !policy.may_call(&id(other), "sysdialog", "print"),
            "{other}"
        );
    }
}

/// "As background" (OFFEN-PLAN 9.12): only the picture viewer hands the desktop a picture, and
/// only as an open descriptor; the shell's other calls stay the helper's.
#[test]
fn only_the_picture_viewer_hands_the_desktop_a_background() {
    let policy = policy();
    let images = id("app.images");
    for call in ["wallpaper_room", "wallpaper"] {
        assert!(policy.may_call(&images, "shell", call), "{call}");
        for other in [
            "app.files",
            "app.media",
            "app.stranger",
            "system.agentd",
            "nobody",
        ] {
            assert!(
                !policy.may_call(&id(other), "shell", call),
                "{other} {call}"
            );
        }
    }
    assert!(policy.may_pass_fd(&images, "shell", "wallpaper"));
    assert!(!policy.may_pass_fd(&images, "shell", "wallpaper_room"));
    for call in ["places", "arrange"] {
        assert!(!policy.may_call(&images, "shell", call), "{call}");
    }
}
