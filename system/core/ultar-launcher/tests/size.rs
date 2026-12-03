//! `launcher.list` names what an installed app takes on the device: its program and its own
//! data, measured by the launcher – never anything a link in the app's folders points to.

mod common;

use common::World;
use ultar_launcher::Launcher;

fn size(launcher: &Launcher, app: &str) -> Option<u64> {
    let apps = launcher.list();
    apps.iter()
        .find(|a| a.app == app)
        .unwrap_or_else(|| panic!("{app} is not listed"))
        .size_bytes
}

fn length(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).unwrap().len()
}

#[test]
fn an_installed_app_is_listed_with_its_program_and_its_data() {
    let mut world = World::new("size");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    let program = length(&world.path("programs/store.tool/bin/app")) + 5;
    assert_eq!(size(&launcher, "store.tool"), Some(program));
    // The app is not running: nobody writes its folders, the number is kept …
    let data = world.path("appdata/store.tool");
    std::fs::create_dir_all(data.join("saved")).unwrap();
    std::fs::write(data.join("saved/notes"), [7; 300]).unwrap();
    // … and what a link in its data points to never counts.
    let outside = world.path("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("big"), vec![0; 1 << 16]).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("escape")).unwrap();
    std::os::unix::fs::symlink(outside.join("big"), data.join("saved/big")).unwrap();
    assert_eq!(size(&launcher, "store.tool"), Some(program));
    // An update measures again: the new program and the data that stayed.
    launcher
        .install(&world.package_own_program("store.tool", "1.10.0", &["run"], false))
        .unwrap();
    assert_eq!(size(&launcher, "store.tool"), Some(program + 1 + 300));
    launcher.uninstall("store.tool", false).unwrap();
    assert!(launcher.list().is_empty());
}

#[test]
fn without_a_program_folder_of_the_launcher_there_is_no_size() {
    let mut world = World::new("size-system");
    let text = world
        .config_text(&["ids", "cell", "groups", "net"], None)
        .replace(
            &format!("programs_root = \"{}/programs\"\n", world.dir.display()),
            "",
        );
    let launcher = world.open(&text);
    launcher
        .install(&world.package("good", "1.0.0", "", true))
        .unwrap();
    std::fs::create_dir_all(world.path("appdata/good")).unwrap();
    std::fs::write(world.path("appdata/good/notes"), "data").unwrap();
    // Its data alone is not the app's size.
    assert_eq!(size(&launcher, "good"), None);
}

#[test]
fn the_size_follows_an_app_that_ran() {
    let mut world = World::new("size-ran");
    let launcher = world.open_default();
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    let before = size(&launcher, "store.tool").expect("measured");
    use ultar_bus::messages::launcher::{InstanceState as S, Role};
    launcher.start("store.tool", Role::Ui, None).unwrap();
    std::fs::write(world.path("appdata/store.tool/written"), [1; 40]).unwrap();
    launcher.stop("store.tool", Role::Ui).unwrap();
    common::wait_state(&launcher, "store.tool", Role::Ui, &[S::Stopped]);
    // Its last instance ended: the number kept from before is not used again.
    assert_eq!(size(&launcher, "store.tool"), Some(before + 40));
}
