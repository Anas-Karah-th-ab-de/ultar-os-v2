//! `launcher.about`: every installed app by its name, whether its program is part of the system,
//! and how much of its room is the person's own data – so that a list of apps shows neither a
//! bare id nor the few bytes an app of the image has in its program folder (seen on G1: "42 B").

mod common;

use common::{root, World};
use std::path::Path;
use ultar_bus::messages::launcher::AppAbout;
use ultar_launcher::Launcher;

fn about(launcher: &Launcher, lang: &str, app: &str) -> AppAbout {
    let mut apps = launcher.about(lang).apps.into_iter();
    apps.find(|a| a.app == app)
        .unwrap_or_else(|| panic!("nothing about {app}"))
}

fn size(launcher: &Launcher, app: &str) -> Option<u64> {
    let mut apps = launcher.list().into_iter();
    apps.find(|a| a.app == app).unwrap().size_bytes
}

fn write(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![7; bytes]).unwrap();
}

const NAMES: &str = "[form]\nnames = { ar = \"النسخ الاحتياطي\", de = \"Datensicherung\", \
                     en = \"Backup\" }\n";

#[test]
fn an_app_of_the_image_is_part_of_the_system_and_only_its_data_counts() {
    let mut world = World::new("about");
    let launcher = world.open_default();
    // its program is a path of the system; the package brings a note of 8 bytes
    launcher
        .install(&world.package("good", "1.0.0", NAMES, true))
        .unwrap();
    // … and one that brings its own program
    launcher
        .install(&world.package_own_program("store.tool", "1.0.0", &["run"], false))
        .unwrap();
    write(&world.path("appdata/good/plans/one"), 300);
    write(&world.path("appdata/store.tool/notes"), 40);

    let good = about(&launcher, "de", "good");
    assert_eq!(
        (good.name.as_str(), good.in_system),
        ("Datensicherung", true)
    );
    assert_eq!(good.data_bytes, Some(300));
    assert_eq!(
        size(&launcher, "good"),
        Some(308),
        "the sum has the note in it"
    );
    // the same after `launcher.list` measured, and in the language that is asked for
    assert_eq!(about(&launcher, "de", "good"), good);
    assert_eq!(about(&launcher, "ar", "good").name, "النسخ الاحتياطي");
    assert_eq!(about(&launcher, "fa", "good").name, "Backup");

    // a manifest that names itself nowhere: the last part of its id
    let tool = about(&launcher, "de", "store.tool");
    assert_eq!((tool.name.as_str(), tool.in_system), ("Tool", false));
    assert_eq!(tool.data_bytes, Some(40));

    launcher.uninstall("good", true).unwrap();
    assert!(launcher.about("de").apps.iter().all(|a| a.app != "good"));
}

#[test]
fn a_program_of_another_system_and_a_language_pack_are_no_part_of_the_system() {
    let mut world = World::new("about-others");
    let accept = ["ids", "cell", "groups", "net"];
    let accept = if root() { &[][..] } else { &accept[..] };
    let text = world.config_text(accept, None)
        + &format!("locales_root = \"{}\"\n", world.path("locales").display());
    std::fs::create_dir_all(world.path("locales")).unwrap();
    let launcher = world.open(&text);
    launcher
        .install_foreign(
            "id = \"foreign.deb-mousepad\"\nversion = \"0.6.2\"\nkind = \"compat-deb\"\n\
             exec = \"/usr/bin/mousepad\"\nname = \"Mousepad\"\npackage = \"mousepad\"\n",
        )
        .unwrap();
    let pack = world.path("pack");
    std::fs::create_dir_all(&pack).unwrap();
    let toml = "tag = \"fa\"\nname = \"فارسی\"\ndirection = \"rtl\"\nscript = \"Arab\"\n\
                plural = \"fa\"\n";
    std::fs::write(pack.join("lang.toml"), toml).unwrap();
    let manifest = "id = \"fa\"\nname = \"fa\"\nversion = \"1.0.0\"\nkind = \"locale\"\n";
    launcher
        .install(&world.sign_dir("fa", manifest, &pack, true))
        .unwrap();

    let program = about(&launcher, "de", "foreign.deb-mousepad");
    assert_eq!(
        (program.name.as_str(), program.in_system),
        ("Mousepad", false)
    );
    let language = about(&launcher, "de", "fa");
    assert_eq!(
        (language.name.as_str(), language.in_system),
        ("فارسی", false)
    );
    assert_eq!(language.data_bytes, None);
}
