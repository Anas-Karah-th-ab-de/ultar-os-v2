//! The bus policy of the drive service (OFFEN-PLAN 9.9): who may open an encrypted drive, and
//! that its password goes from the system dialog to the drive service and nowhere else.

use crate::policy_tests::{id, policy};
use ultar_bus::Pattern;

/// Everybody else on the bus that has something to do with drives or with the person.
const OTHERS: [&str; 8] = [
    "app.disks",
    "app.files",
    "app.settings",
    "app.some-store-app",
    "system.shell",
    "system.mesh",
    "system.foreign",
    "system.agentd",
];

#[test]
fn only_the_drive_service_asks_for_the_password_of_a_drive() {
    let policy = policy();
    let volumed = id("system.volumed");
    assert!(policy.may_register(&volumed, "volumes"));
    assert!(policy.may_call(&volumed, "sysdialog", "drive_password"));
    for name in OTHERS {
        let other = id(name);
        let asks = policy.may_call(&other, "sysdialog", "drive_password");
        assert!(!asks, "{name}");
        assert!(!policy.may_register(&other, "volumes"), "{name}");
    }
    // it asks for nothing else in the system's frame
    for method in ["permission", "doc_sign", "pick"] {
        assert!(!policy.may_call(&volumed, "sysdialog", method), "{method}");
    }
}

#[test]
fn only_the_drives_app_asks_for_a_change_of_a_disk_and_volumed_asks_an_administrator() {
    let policy = policy();
    for name in OTHERS {
        for method in ["disks", "disk_change"] {
            let may = policy.may_call(&id(name), "volumes", method);
            assert_eq!(may, name == "app.disks", "{name} {method}");
        }
    }
    let volumed = id("system.volumed");
    assert!(policy.may_call(&volumed, "sysdialog", "authenticate"));
    // the app itself cannot ask the administrator, nor say that one agreed
    let app = id("app.disks");
    assert!(!policy.may_call(&app, "sysdialog", "authenticate"));
    assert!(!policy.may_register(&app, "sysdialog"));
}

#[test]
fn a_drive_is_unlocked_from_files_and_from_drives() {
    let policy = policy();
    for name in OTHERS {
        let may = policy.may_call(&id(name), "volumes", "unlock");
        assert_eq!(may, matches!(name, "app.disks" | "app.files"), "{name}");
    }
}

/// Who only says what a drive is called hears of the drives and calls nothing of their service;
/// nobody but that service tells of them, so a name in the system's dialog is its word.
#[test]
fn who_names_a_drive_only_listens() {
    let policy = policy();
    let state = Pattern::parse("volumes.state").unwrap();
    let naming = ["system.sysdialog", "app.store", "app.office-suite"];
    for name in naming {
        assert!(policy.may_subscribe(&id(name), &state), "{name}");
        for method in [
            "eject",
            "mount",
            "unlock",
            "format",
            "usage",
            "disks",
            "disk_change",
        ] {
            let may = policy.may_call(&id(name), "volumes", method);
            assert!(!may, "{name} {method}");
        }
    }
    for name in OTHERS.iter().chain(&naming) {
        assert!(!policy.may_publish(&id(name), "volumes.state"), "{name}");
    }
    assert!(policy.may_publish(&id("system.volumed"), "volumes.state"));
    assert!(!policy.may_subscribe(&id("app.some-store-app"), &state));
}
