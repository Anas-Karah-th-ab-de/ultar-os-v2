//! The cache folder of an app (OFFEN-PLAN 2.6a (1)): the app hears where it is, the launcher
//! names and empties it while the app does not run – and nothing beside it, never through a link.

mod common;

use common::World;
use std::path::Path;
use ultar_bus::messages::launcher::{CacheItem, InstanceState as S, Role};
use ultar_launcher::{LaunchError, Launcher};

fn caches(launcher: &Launcher) -> Vec<(String, Option<u64>)> {
    let items = launcher.cache_items().items;
    let of = |item: CacheItem| (item.app, item.bytes);
    items.into_iter().map(of).collect()
}

fn fill(data: &Path, below: &str, bytes: usize) {
    let path = data.join(below);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![7; bytes]).unwrap();
}

fn names(apps: &[&str]) -> Vec<String> {
    apps.iter().map(|app| (*app).to_owned()).collect()
}

#[test]
fn a_cache_goes_while_its_app_rests_and_nothing_beside_it() {
    let mut world = World::new("caches");
    let launcher = world.open_default();
    for app in ["good", "other", "evil"] {
        let package = world.package(app, "1.0.0", "", true);
        launcher.install(&package).unwrap();
    }
    let data = |app: &str| world.path("appdata").join(app);
    fill(&data("good"), ".cache/pages/a", 700);
    fill(&data("good"), ".cache/b", 50);
    fill(&data("good"), "letters/one", 11);
    // an empty cache is no line, and one that is a link is no cache: what it points to is data
    std::fs::create_dir(data("other").join(".cache")).unwrap();
    fill(&data("evil"), "letters/two", 22);
    std::os::unix::fs::symlink("letters", data("evil").join(".cache")).unwrap();
    // a link out of a cache goes as a link
    std::os::unix::fs::symlink("../letters", data("good").join(".cache/out")).unwrap();
    assert_eq!(caches(&launcher), [("good".to_owned(), Some(750))]);

    // not while the app runs
    launcher.start("good", Role::Ui, None).unwrap();
    assert!(caches(&launcher).is_empty());
    let reply = launcher.cache_free(&names(&["good"])).unwrap();
    assert_eq!((reply.freed, reply.removed), (0, 0));
    assert!(data("good").join(".cache/b").is_file());
    launcher.stop("good", Role::Ui).unwrap();
    common::wait_state(&launcher, "good", Role::Ui, &[S::Stopped]);

    // a path is no app, an unknown app and a link are passed over
    for bad in ["../good", "/etc", ""] {
        let refused = launcher.cache_free(&names(&["good", bad]));
        assert_eq!(refused, Err(LaunchError::Invalid), "{bad}");
    }
    assert!(data("good").join(".cache/b").is_file());
    let all = names(&["good", "evil", "missing"]);
    let reply = launcher.cache_free(&all).unwrap();
    assert_eq!((reply.freed, reply.removed), (750, 1));
    assert!(!data("good").join(".cache").exists());
    let kept = |app: &str, file: &str| std::fs::read(data(app).join(file)).unwrap().len();
    assert_eq!(
        (kept("good", "letters/one"), kept("evil", "letters/two")),
        (11, 22)
    );
    assert!(data("evil").join(".cache").is_symlink());
    assert!(caches(&launcher).is_empty());
}

#[test]
fn an_app_hears_where_its_cache_is() {
    let mut world = World::new("caches-env");
    let launcher = world.open_default();
    // the program itself makes the folder and writes into it, as a cell lets it
    let run = "mkdir -p \\\"$XDG_CACHE_HOME\\\" && printf 12345 > \\\"$XDG_CACHE_HOME/x\\\"";
    let text = format!(
        "id = \"good\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.good.name\"\n\
         exec = \"/bin/sh\"\nargs = [\"-c\", \"{run}\"]\n"
    );
    launcher.install(&world.sign("good", &text, true)).unwrap();
    launcher.start("good", Role::Ui, None).unwrap();
    common::wait_state(&launcher, "good", Role::Ui, &[S::Stopped, S::Crashed]);
    assert_eq!(caches(&launcher), [("good".to_owned(), Some(5))]);
    assert!(world.path("appdata/good/.cache/x").is_file());
}
