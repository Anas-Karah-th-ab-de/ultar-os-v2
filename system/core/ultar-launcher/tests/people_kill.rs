//! `kill -9` at every step of an exchange of two persons (OFFEN-PLAN 1.6): a launcher in a
//! process of its own changes the person in front and ends itself with `SIGKILL` before its
//! n-th change on the disk. After every one of these ends the next launcher has one person's
//! things in place, whole, and the other's put away, whole – in files, app data, rights and
//! shares – and both still get exactly their own.

mod common;

use common::World;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
use ultar_bus::messages::launcher::{PersonFront, PersonOutcome as P};
use ultar_launcher::config::Config;
use ultar_launcher::platform::Platform;
use ultar_launcher::Launcher;
use ultar_service::log::Logger;

const AT: &str = "ULTAR_TEST_KILL_AT";
const CONFIG: &str = "ULTAR_TEST_KILL_CONFIG";
/// More steps than an exchange has.
const MANY: usize = 200;

fn person(uid: u32) -> PersonFront {
    PersonFront {
        user: if uid == 1000 { "anas" } else { "leila" }.into(),
        uid: Some(uid),
        owner: Some(1000),
    }
}

fn config(world: &World) -> String {
    let d = world.dir.display();
    format!(
        "{}areas_root = \"{d}/areas\"\npeople_root = \"{d}/people\"\n",
        world.config_text(&["ids", "cell", "groups", "net"], None)
    )
}

fn open(config: &str) -> std::sync::Arc<Launcher> {
    let config = Config::parse(config).unwrap();
    let platform = Platform::seen(None, None);
    Launcher::open(config, platform, common::helper(), Logger::discard()).unwrap()
}

/// The launcher that is killed (does nothing when the tests run it as one of theirs).
#[test]
fn the_launcher_that_is_killed() {
    let Ok(at) = std::env::var(AT) else {
        return;
    };
    let at: usize = at.parse().unwrap();
    let config = std::fs::read_to_string(std::env::var_os(CONFIG).unwrap()).unwrap();
    let mut step = 0;
    let outcome = open(&config).person_front_at(&person(1002), &mut || {
        if step == at {
            let me = std::process::id();
            let _ = ultar_sys::cell::send_signal(me, ultar_sys::cell::StopSignal::Kill);
            loop {
                std::thread::park();
            }
        }
        step += 1;
    });
    assert_eq!(outcome, P::Done);
}

/// Whether the process came to its end before it was killed.
fn change(world: &World, at: usize) -> bool {
    let done = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_launcher_that_is_killed", "--test-threads=1"])
        .env(AT, at.to_string())
        .env(CONFIG, world.path("launcher.toml"))
        .output()
        .unwrap();
    let killed = std::os::unix::process::ExitStatusExt::signal(&done.status) == Some(9);
    assert!(killed || done.status.success(), "{done:?}");
    done.status.success()
}

fn put(root: &Path, uid: u32) {
    for at in [
        "areas/documents/a/brief.txt",
        "areas/desktop/.hidden",
        "appdata/store.good/Notes/a.txt",
        "appdata/store.other/profile",
    ] {
        let at = root.join(at);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, uid.to_string()).unwrap();
    }
}

fn texts(below: &Path, all: &mut BTreeSet<(String, String)>, root: &Path) {
    for entry in std::fs::read_dir(below).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            texts(&path, all, root);
        } else {
            let at = path.strip_prefix(root).unwrap().display().to_string();
            all.insert((at, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// The files below `areas` and `appdata` of `root`: all four of one person, or none.
fn owner(root: &Path) -> Option<u32> {
    let mut all = BTreeSet::new();
    for own in ["areas", "appdata"] {
        texts(&root.join(own), &mut all, root);
    }
    let owners: BTreeSet<&String> = all.iter().map(|(_, text)| text).collect();
    assert!(owners.len() <= 1, "two people in one place: {all:?}");
    let owner = owners.first()?.parse().unwrap();
    assert_eq!(all.len(), 4, "not whole: {all:?}");
    Some(owner)
}

/// A device with the things of both, `1000` in front, rights and a share of `1000`'s.
fn device(tag: &str) -> World {
    let world = World::new(tag);
    std::fs::create_dir_all(world.path("share")).unwrap();
    std::fs::write(world.path("launcher.toml"), config(&world)).unwrap();
    let launcher = open(&config(&world));
    let extra = "[permissions]\nnetwork = \"ask\"\n";
    for app in ["store.good", "store.other"] {
        let package = world.package(app, "1.0.0", extra, false);
        launcher.install(&package).unwrap();
    }
    assert_eq!(launcher.person_front(&person(1002)), P::Done);
    put(&world.dir, 1002);
    launcher
        .set_permission("store.other", "network", true)
        .unwrap();
    assert_eq!(launcher.person_front(&person(1000)), P::Done);
    put(&world.dir, 1000);
    launcher
        .set_permission("store.good", "network", true)
        .unwrap();
    let place = "files://documents/a/brief.txt";
    launcher.share_add("app.files", place, "mesh:dev1").unwrap();
    world
}

/// Everything of `uid`'s is in effect, and nothing of the other's.
fn theirs(world: &World, launcher: &Launcher, uid: u32) {
    assert_eq!(owner(&world.dir), Some(uid));
    let home = |uid: u32| world.path("people").join(uid.to_string());
    assert_eq!(owner(&home(2002 - uid)), Some(2002 - uid));
    assert_eq!(owner(&home(uid)), None);
    let granted = |app: &str| launcher.permissions(app).unwrap().declared[0].granted;
    let first = uid == 1000;
    assert_eq!(
        (granted("store.good"), granted("store.other")),
        (first, !first)
    );
    assert_eq!(launcher.share_list().len(), usize::from(first));
}

#[test]
fn whoever_kills_the_launcher_mixes_nobodys_things() {
    let (mut kills, mut first, mut second) = (0, 0, 0);
    for at in 0..MANY {
        let world = device("people-kill");
        let done = change(&world, at);
        // what lies in place the moment after the end has one owner, whole or not
        let mut in_place = BTreeSet::new();
        for own in ["areas", "appdata"] {
            texts(&world.path(own), &mut in_place, &world.dir);
        }
        let owners: BTreeSet<_> = in_place.iter().map(|(_, text)| text.clone()).collect();
        assert!(owners.len() <= 1, "killed at {at}: {in_place:?}");
        // the next launcher: one person's, whole
        let launcher = open(&config(&world));
        let uid = owner(&world.dir).unwrap();
        theirs(&world, &launcher, uid);
        // nobody is in front before somebody signs in; then each finds their own
        let start = launcher.start("store.good", ultar_bus::messages::launcher::Role::Ui, None);
        assert_eq!(start, Err(ultar_launcher::error::LaunchError::Nobody));
        for uid in [1002, 1000, 1002] {
            assert_eq!(launcher.person_front(&person(uid)), P::Done);
            theirs(&world, &launcher, uid);
        }
        if done {
            break;
        }
        kills += 1;
        *(if uid == 1000 { &mut first } else { &mut second }) += 1;
    }
    eprintln!("{kills} kills: {first} taken back, {second} finished");
    assert!(first > 5 && second > 5 && kills < MANY, "{first} {second}");
}
