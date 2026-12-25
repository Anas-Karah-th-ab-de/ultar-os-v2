//! The bus policy's part of "one person at a time" (OFFEN-PLAN 1.6,
//! `docs/archiv/architecture/adr-personen.md`), checked against the shipped
//! `rootfs/etc/ultar/bus-policy.toml` and the shipped service files.

use crate::service_files_tests::etc;
use ultar_bus::{Identity, Pattern, Policy};

const IN_FRONT: &str = "session.state";
const REMOVED: &str = "account.removed";

/// Services that follow who is in front and leave nothing about a person on the disk. A service
/// that starts to keep something per person comes off this list and handles [`REMOVED`]
/// (`ultar_svckit::person::forget_removed`).
const KEEPS_NOTHING: [(&str, &str); 9] = [
    (
        "system.captured",
        "pictures lie in the person's home, which the account service deletes",
    ),
    (
        "system.devd",
        "whether anybody is signed in; a yes to a device counts for the whole machine",
    ),
    (
        "system.launcher",
        "asked by the account service itself (launcher.person_remove)",
    ),
    ("system.lock", "the accounts and the state of the lock"),
    ("system.mediad", "what plays now, in memory"),
    ("system.powerd", "how many people are signed in"),
    ("system.screend", "the running view of another device"),
    ("system.sysdialog", "the open question"),
    ("system.volumed", "whose drives are mounted now"),
];

fn id(name: &str) -> Identity {
    Identity::new(name).unwrap()
}

/// Every identity the shipped rules name.
fn everybody() -> Vec<String> {
    let text = std::fs::read_to_string(etc().join("bus-policy.toml")).unwrap();
    let table: toml::Table = text.parse().unwrap();
    let rules = table["rule"].as_array().unwrap().iter();
    let mut names: Vec<String> = rules
        .map(|rule| rule["identity"].as_str().unwrap().to_owned())
        .filter(|name| !name.contains('*'))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Whoever knows who is in front may keep something of that person: it hears of removed
/// accounts, or it is known to keep nothing. Only the account service says it.
#[test]
fn whoever_keeps_something_of_a_person_hears_when_the_account_is_removed() {
    let policy = Policy::load(&etc().join("bus-policy.toml")).unwrap();
    let hears = |name: &str, topic: &str| {
        let pattern = Pattern::parse(topic).unwrap();
        policy.may_subscribe(&id(name), &pattern)
    };
    for name in everybody() {
        let only_now = KEEPS_NOTHING.iter().any(|(who, _)| *who == name);
        if hears(&name, IN_FRONT) || only_now {
            let forgets = hears(&name, REMOVED);
            assert!(
                forgets != only_now,
                "{name}: forgets {forgets}, keeps nothing {only_now}"
            );
        }
        let says = policy.may_publish(&id(&name), REMOVED);
        assert_eq!(says, name == "system.accountd", "{name}");
    }
}

/// A resting service would hear of a removed account only when something else wakes it: until
/// then the person's things would lie there.
#[test]
fn a_removed_account_wakes_the_services_that_rest() {
    let policy = Policy::load(&etc().join("bus-policy.toml")).unwrap();
    let removed = Pattern::parse(REMOVED).unwrap();
    let mut woken = 0;
    for entry in std::fs::read_dir(etc().join("services")).unwrap() {
        let path = entry.unwrap().path();
        let table: toml::Table = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        let Some(wake) = table.get("wake").and_then(|w| w.as_array()) else {
            continue;
        };
        // (the service's identity is that of the bus socket it is started with)
        let args = table["args"].as_array().unwrap().iter();
        let socket = args.filter_map(|a| a.as_str()?.strip_prefix("/run/ultar/bus/"));
        let Some(name) = socket.filter_map(|s| s.strip_suffix(".sock")).next() else {
            continue;
        };
        let wakes = wake
            .iter()
            .any(|w| w.as_str() == Some("topic:account.removed"));
        let hears = policy.may_subscribe(&id(&format!("system.{name}")), &removed);
        assert_eq!(wakes, hears, "{}", path.display());
        woken += usize::from(wakes);
    }
    assert!(woken >= 6, "{woken}");
}
