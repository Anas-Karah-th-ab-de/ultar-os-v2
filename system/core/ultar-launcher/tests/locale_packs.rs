//! Language packs from the Store (UI plan §3.6, S27/S30): a package of kind `locale` signed with
//! a system key is unpacked into the language folder, listed with the apps and removed again;
//! a Store publisher's key, a pack whose `lang.toml` names another tag and a downgrade are
//! refused.

mod common;

use common::{root, World};
use ultar_launcher::error::{LaunchError, PackageError};

fn manifest(tag: &str, version: &str) -> String {
    format!("id = \"{tag}\"\nname = \"{tag}\"\nversion = \"{version}\"\nkind = \"locale\"\n")
}

fn open(world: &mut World) -> std::sync::Arc<ultar_launcher::launcher::Launcher> {
    let accept = if root() {
        vec![]
    } else {
        vec!["ids", "cell", "groups", "net"]
    };
    let text = world.config_text(&accept, None)
        + &format!("locales_root = \"{}\"\n", world.path("locales").display());
    std::fs::create_dir_all(world.path("locales")).unwrap();
    world.open(&text)
}

fn payload(world: &World, tag: &str) -> std::path::PathBuf {
    let src = world.path(&format!("src-{tag}"));
    std::fs::create_dir_all(&src).unwrap();
    let toml = format!(
        "tag = \"{tag}\"\nname = \"Test\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"fa\"\n"
    );
    std::fs::write(src.join("lang.toml"), toml).unwrap();
    std::fs::write(src.join("ultar-desktop.ftl"), "desk.bar.trash = سطل\n").unwrap();
    src
}

#[test]
fn a_language_pack_is_installed_listed_and_removed() {
    let mut world = World::new("locale-pack");
    let launcher = open(&mut world);
    let src = payload(&world, "fa");
    let package = world.sign_dir("fa", &manifest("fa", "1.0.0"), &src, true);
    let reply = launcher.install(&package).unwrap();
    assert_eq!(
        (reply.app.as_str(), reply.profile.as_str()),
        ("fa", "locale")
    );
    let dir = world.path("locales/fa");
    assert!(dir.join("lang.toml").is_file() && dir.join("ultar-desktop.ftl").is_file());
    let listed = launcher.list();
    let pack = listed.iter().find(|a| a.app == "fa").expect("listed");
    assert_eq!(
        (pack.profile.as_str(), pack.version.as_str()),
        ("locale", "1.0.0")
    );
    // an older version never replaces it
    let older = world.sign_dir("fa-old", &manifest("fa", "0.9.0"), &src, true);
    assert_eq!(
        launcher.install(&older),
        Err(LaunchError::Package(PackageError::Downgrade))
    );
    launcher.uninstall("fa", false).unwrap();
    assert!(!dir.exists());
    assert!(launcher.list().iter().all(|a| a.app != "fa"));
}

#[test]
fn only_a_system_key_may_bring_a_language_and_its_folder_must_match() {
    let mut world = World::new("locale-refused");
    let launcher = open(&mut world);
    let src = payload(&world, "ps");
    // a Store publisher's key: the words of the system dialogs are not theirs to change
    let store = world.sign_dir("ps", &manifest("ps", "1.0.0"), &src, false);
    assert_eq!(
        launcher.install(&store),
        Err(LaunchError::Package(PackageError::Publisher))
    );
    // the pack's lang.toml names another language
    let other = world.sign_dir("tr", &manifest("tr", "1.0.0"), &src, true);
    assert_eq!(
        launcher.install(&other),
        Err(LaunchError::Package(PackageError::Payload))
    );
    // a built-in language is never a pack
    let arabic = world.sign_dir("ar", &manifest("ar", "1.0.0"), &payload(&world, "ar"), true);
    assert!(launcher.install(&arabic).is_err());
    let left: Vec<_> = std::fs::read_dir(world.path("locales"))
        .unwrap()
        .flatten()
        .collect();
    assert!(left.is_empty(), "nothing stays: {left:?}");
}
