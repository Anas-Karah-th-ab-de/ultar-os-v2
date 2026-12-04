//! The payload of a package becomes the app's program: unpacked by the launcher into its
//! own tree, started from there (in a cell: at `/app`), replaced by an update, gone after
//! an uninstall – and never written anywhere else.

mod common;

use common::{wait_state, Collector, World};
use ultar_bus::messages::launcher::{InstanceState as S, Role};
use ultar_launcher::error::{LaunchError, PackageError};

fn manifest(id: &str, exec: &str) -> String {
    format!(
        "id = \"{id}\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.{id}.name\"\n\
         exec = \"{exec}\"\nargs = [\"run\"]\n"
    )
}

#[test]
fn an_installed_package_runs_its_own_program() {
    let mut world = World::new("own-program");
    let collector = Collector::listen(&world.path("out.sock"));
    let launcher = world.open_default();
    let package = world.package_own_program("store.tool", "1.0.0", &["info"], false);
    let reply = launcher.install(&package).unwrap();
    assert_eq!(reply.profile, "app.standard");
    let program = world.path("programs/store.tool/bin/app");
    assert!(program.is_file(), "the payload was not unpacked");
    // nothing but the app's directory below the programs root
    let names: Vec<_> = std::fs::read_dir(world.path("programs"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, ["store.tool"]);
    launcher.start("store.tool", Role::Ui, None).unwrap();
    // the program that ran is the one of the package
    let line = collector
        .wait_for("app-store_tool", "TESTAPP uid=")
        .expect("the package's program did not run");
    assert!(line.contains("app=store.tool"), "{line}");
}

#[test]
fn an_update_replaces_the_program_and_an_uninstall_removes_it() {
    let mut world = World::new("update-program");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    let version = world.path("programs/store.tool/version");
    assert_eq!(std::fs::read_to_string(&version).unwrap(), "1.0.0");
    launcher.start("store.tool", Role::Ui, None).unwrap();
    // an update while the app runs: the running one keeps its files, the next start is new
    launcher
        .install(&world.package_own_program("store.tool", "1.1.0", &["run"], false))
        .unwrap();
    assert_eq!(std::fs::read_to_string(&version).unwrap(), "1.1.0");
    // the running instance still has the version it was started from …
    let held = world.path("programs/.old-store.tool/version");
    assert_eq!(std::fs::read_to_string(&held).unwrap(), "1.0.0");
    // … and a second update has to wait until it ended
    assert_eq!(
        launcher.install(&world.package_own_program("store.tool", "1.2.0", &["run"], false)),
        Err(LaunchError::Busy)
    );
    assert_eq!(std::fs::read_to_string(&version).unwrap(), "1.1.0");
    // a refused downgrade leaves the program as it is
    assert_eq!(
        launcher.install(&world.package_own_program("store.tool", "1.0.5", &["run"], false)),
        Err(LaunchError::Package(PackageError::Downgrade))
    );
    assert_eq!(std::fs::read_to_string(&version).unwrap(), "1.1.0");
    launcher.stop("store.tool", Role::Ui).unwrap();
    wait_state(&launcher, "store.tool", Role::Ui, &[S::Stopped]);
    assert!(!held.exists(), "the version before goes when the app ended");
    launcher
        .install(&world.package_own_program("store.tool", "1.2.0", &["run"], false))
        .unwrap();
    assert_eq!(std::fs::read_to_string(&version).unwrap(), "1.2.0");
    launcher.start("store.tool", Role::Ui, None).unwrap();
    launcher.uninstall("store.tool", false).unwrap();
    assert_eq!(
        std::fs::read_dir(world.path("programs")).unwrap().count(),
        0
    );
    assert_eq!(
        launcher.start("store.tool", Role::Ui, None),
        Err(LaunchError::UnknownApp)
    );
}

#[test]
fn a_package_without_the_program_it_names_is_refused() {
    let mut world = World::new("missing-program");
    let launcher = world.open_default();
    let src = world.path("payload");
    std::fs::create_dir_all(src.join("bin")).unwrap();
    std::fs::write(src.join("bin/data"), "not executable").unwrap();
    for exec in ["/app/bin/app", "/app/bin/data", "/app/bin"] {
        let package = world.sign_dir("missing", &manifest("store.tool", exec), &src, false);
        assert_eq!(
            launcher.install(&package),
            Err(LaunchError::Package(PackageError::Program)),
            "{exec}"
        );
    }
    assert_eq!(
        std::fs::read_dir(world.path("programs")).unwrap().count(),
        0
    );
    assert!(launcher.list().is_empty());
}

#[test]
fn a_package_without_a_programs_root_cannot_bring_a_program() {
    let mut world = World::new("no-programs-root");
    let text = world
        .config_text(&["ids", "cell", "groups", "net"], None)
        .replace(
            &format!("programs_root = \"{}/programs\"\n", world.dir.display()),
            "",
        );
    assert!(!text.contains("programs_root"));
    let launcher = world.open(&text);
    assert_eq!(
        launcher.install(&world.package_own_program("store.tool", "1.0.0", &["run"], false)),
        Err(LaunchError::Package(PackageError::Program))
    );
    // a package whose program is part of the system installs as before
    launcher
        .install(&world.package("good", "1.0.0", "", true))
        .unwrap();
    assert!(!world.path("programs").exists());
}

/// An update is not a new installation: what the person saved in the app, the app's user id
/// and what they allowed it all stay.
#[test]
fn an_update_keeps_the_data_the_user_id_and_the_grants() {
    let mut world = World::new("update-keeps-data");
    let launcher = world.open_default();
    let network = "[permissions]\nnetwork = \"allowed\"\n";
    let first = launcher
        .install(&world.package("store.notes", "1.0.0", network, false))
        .unwrap();
    launcher
        .set_permission("store.notes", "network", true)
        .unwrap();
    let note = world.path("appdata/store.notes/notes.txt");
    std::fs::write(&note, b"my notes").unwrap();
    let second = launcher
        .install(&world.package("store.notes", "1.1.0", network, false))
        .unwrap();
    assert_eq!(second.uid, first.uid, "the app keeps its user id");
    assert_eq!(std::fs::read(&note).unwrap(), b"my notes", "the data stays");
    let granted: Vec<_> = second
        .declared
        .iter()
        .filter(|p| p.granted)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(granted, ["network"], "what was allowed stays allowed");
    // installing the same version again (a repair) keeps everything too
    launcher
        .install(&world.package("store.notes", "1.1.0", network, false))
        .unwrap();
    assert_eq!(std::fs::read(&note).unwrap(), b"my notes");
}
