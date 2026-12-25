//! Going back to the version before an update (OFFEN-PLAN 2.13): the launcher keeps the
//! version before (program, manifest, signer) and returns to exactly that one – data, user id
//! and grants stay – never to a package from outside, never while the app runs, never across
//! a revoked key; `launcher.install` still refuses every downgrade.

mod common;

use common::{root, wait_state, World};
use ultar_bus::messages::launcher::{HistoryKind, InstanceState as S, Role};
use ultar_launcher::error::{LaunchError, PackageError};

const NO_PREVIOUS: LaunchError = LaunchError::Package(PackageError::NoPrevious);

fn version(world: &World) -> String {
    std::fs::read_to_string(world.path("programs/store.tool/version")).unwrap()
}

#[test]
fn an_app_goes_back_to_the_version_before_its_update_and_keeps_its_data() {
    let mut world = World::new("rollback");
    let launcher = world.open_default();
    // nothing to go back to after a first installation
    let first = launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    assert_eq!(launcher.history("store.tool").unwrap().rollback, None);
    let note = world.path("appdata/store.tool/note.txt");
    std::fs::write(&note, b"mine").unwrap();
    launcher
        .install(&world.package_own_program("store.tool", "1.1.0", &["run"], false))
        .unwrap();
    assert_eq!(version(&world), "1.1.0");
    let history = launcher.history("store.tool").unwrap();
    assert_eq!(history.rollback.as_deref(), Some("1.0.0"));
    let kinds: Vec<_> = history
        .entries
        .iter()
        .map(|e| (e.kind, e.version.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (HistoryKind::Installed, "1.0.0"),
            (HistoryKind::Updated, "1.1.0")
        ]
    );
    // counter-check: the ordinary way down stays closed
    assert_eq!(
        launcher.install(&world.package_own_program("store.tool", "1.0.0", &["run"], false)),
        Err(LaunchError::Package(PackageError::Downgrade))
    );
    // not while the app runs
    launcher.start("store.tool", Role::Ui, None).unwrap();
    assert_eq!(launcher.rollback("store.tool"), Err(LaunchError::Busy));
    launcher.stop("store.tool", Role::Ui).unwrap();
    wait_state(&launcher, "store.tool", Role::Ui, &[S::Stopped]);
    back_and_forth(&world, &launcher, first.uid, &note);
}

/// Goes back to 1.0.0 once, and forward again by an update; then removes the app.
fn back_and_forth(
    world: &World,
    launcher: &std::sync::Arc<ultar_launcher::launcher::Launcher>,
    uid: u32,
    note: &std::path::Path,
) {
    let back = launcher.rollback("store.tool").unwrap();
    assert_eq!(
        (back.app.as_str(), back.version.as_str()),
        ("store.tool", "1.0.0")
    );
    assert_eq!(version(world), "1.0.0", "the program of the version before");
    assert_eq!(std::fs::read(note).unwrap(), b"mine", "the data stays");
    let listed = launcher.list();
    let app = listed.iter().find(|a| a.app == "store.tool").unwrap();
    assert_eq!(app.version, "1.0.0");
    assert_eq!(app.uid, uid, "the user id stays");
    // the version replaced is not kept: once only, and it comes back as an update
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    let history = launcher.history("store.tool").unwrap();
    assert_eq!(
        history.entries.last().unwrap().kind,
        HistoryKind::RolledBack
    );
    assert_eq!(history.rollback, None);
    launcher
        .install(&world.package_own_program("store.tool", "1.1.0", &["run"], false))
        .unwrap();
    assert_eq!(version(world), "1.1.0");
    // the app runs from the version it went back to
    launcher.start("store.tool", Role::Ui, None).unwrap();
    launcher.uninstall("store.tool", false).unwrap();
    assert_eq!(
        std::fs::read_dir(world.path("programs")).unwrap().count(),
        0,
        "nothing kept after the app was removed"
    );
}

/// The script that prepares the Store's steps on a device (`tools/kern-test/geraet-store.sh`)
/// puts down what the launcher itself keeps after an update: the way back is offered, leads
/// there, and forward again.
#[test]
fn the_device_script_puts_down_a_version_to_go_back_to() {
    let mut world = World::new("rollback-script");
    let launcher = world.open_default();
    let package = world.package_own_program("store.tool", "1.0.0", &["run"], false);
    launcher.install(&package).unwrap();
    let device = world.path("geraet/ultar");
    std::fs::create_dir_all(&device).unwrap();
    for (name, there) in [
        ("launcher", "state"),
        ("programs", "programs"),
        ("appdata", "appdata"),
    ] {
        std::os::unix::fs::symlink(world.path(there), device.join(name)).unwrap();
    }
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let out = std::process::Command::new("sh")
        .arg(repo.join("tools/kern-test/geraet-store.sh"))
        .args(["fassung", "store.tool"])
        .env("DATEN", world.path("geraet"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.ends_with("OK\n"), "{said}");
    let history = launcher.history("store.tool").unwrap();
    assert_eq!(history.rollback.as_deref(), Some("0.0.1"));
    let first = history.entries.first().map(|e| e.version.as_str());
    assert_eq!(first, Some("0.0.1"), "the Store lists it");
    assert_eq!(launcher.rollback("store.tool").unwrap().version, "0.0.1");
    launcher.install(&package).unwrap();
    let kept = launcher.history("store.tool").unwrap().rollback;
    assert_eq!(kept.as_deref(), Some("0.0.1"), "kept again");
}

/// OFFEN-PLAN 2.7: after a publisher's key change the version before is still there to go back
/// to, but only with the hand-over the old key signed.
#[test]
fn the_way_back_leads_over_a_key_change_that_was_handed_over() {
    let mut world = World::new("rollback-handover");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    let key = world.another_key("keys", "store.new");
    let public = std::fs::read_to_string(world.path("keys/store.new.ed25519")).unwrap();
    let handed = ultar_pkg::handover::sign("store", &world.store_key, &public).unwrap();
    let file = world.path("keys/store.handover");
    std::fs::write(&file, &handed).unwrap();
    // the same program and manifest in a higher version, signed by the new key
    world.package_own_program("store.tool", "2.0.0", &["run"], false);
    let text = std::fs::read_to_string(world.path("manifest-store.tool-2.0.0.toml")).unwrap();
    let program = world.path("payload-store.tool-2.0.0");
    let package = world.sign_dir_with("rekeyed", &text, &program, &key);
    launcher.install(&package).unwrap();
    assert_eq!(version(&world), "2.0.0");
    // without the hand-over the kept version is another signer's
    std::fs::remove_file(&file).unwrap();
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    std::fs::write(&file, &handed).unwrap();
    launcher.rollback("store.tool").unwrap();
    assert_eq!(version(&world), "1.0.0");
    // and forward again
    launcher.install(&package).unwrap();
    assert_eq!(version(&world), "2.0.0");
}

#[test]
fn an_update_of_a_running_app_keeps_the_version_before_when_it_ended() {
    let mut world = World::new("rollback-live");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    launcher.start("store.tool", Role::Ui, None).unwrap();
    launcher
        .install(&world.package_own_program("store.tool", "2.0.0", &["run"], false))
        .unwrap();
    // announced, but the running instance still holds the files
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    launcher.stop("store.tool", Role::Ui).unwrap();
    wait_state(&launcher, "store.tool", Role::Ui, &[S::Stopped]);
    assert!(!world.path("programs/.old-store.tool").exists());
    assert_eq!(
        launcher.history("store.tool").unwrap().rollback.as_deref(),
        Some("1.0.0")
    );
    launcher.rollback("store.tool").unwrap();
    assert_eq!(version(&world), "1.0.0");
}

#[test]
fn the_version_before_can_be_freed_and_then_there_is_no_way_back() {
    let mut world = World::new("rollback-free");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    launcher
        .install(&world.package_own_program("store.tool", "1.1.0", &["run"], false))
        .unwrap();
    let items = launcher.free_items().items;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].app, "store.tool");
    assert!(items[0].bytes.is_some_and(|b| b > 0));
    let freed = launcher
        .free(&[ultar_bus::messages::launcher::FreeRef {
            kind: items[0].kind,
            app: "store.tool".into(),
        }])
        .unwrap();
    assert_eq!(freed.removed, 1);
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    assert_eq!(version(&world), "1.1.0");
}

#[test]
fn a_revoked_signer_or_a_tampered_record_takes_the_way_back_away() {
    let mut world = World::new("rollback-checks");
    let config = format!(
        "{}publish_root = \"{}\"\n",
        if root() {
            let tree = world.fake_group_tree();
            world.config_text(&[], Some(&tree))
        } else {
            world.config_text(&["ids", "cell", "groups", "net"], None)
        },
        world.path("publish").display()
    );
    let launcher = world.open(&config);
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    launcher
        .install(&world.package_own_program("store.tool", "1.1.0", &["run"], false))
        .unwrap();
    // a record that names another version than its manifest is not trusted
    let record = world.path("programs/.prev-store.tool/record");
    let text = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, text.replace("1.0.0", "1.0.9")).unwrap();
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    std::fs::write(&record, &text).unwrap();
    // a manifest that names more than the version before had is not admitted silently: it
    // must still name this app
    let manifest = world.path("programs/.prev-store.tool/manifest.toml");
    let bytes = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, bytes.replace("store.tool", "store.other")).unwrap();
    assert_eq!(launcher.rollback("store.tool"), Err(NO_PREVIOUS));
    std::fs::write(&manifest, &bytes).unwrap();
    // the store key is revoked: the kept version of its signer does not come back
    world.publish_store_key_revoked(5);
    assert_eq!(
        launcher.rollback("store.tool"),
        Err(LaunchError::Package(PackageError::Revoked))
    );
    assert_eq!(version(&world), "1.1.0");
}
