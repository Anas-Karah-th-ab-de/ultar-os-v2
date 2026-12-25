//! The real `ultar-folderwatch` on a bus: Settings has a folder of the areas watched; a new file
//! there is told as the folder's id alone (no name), once; a file in a folder below, a folder
//! outside the areas and a caller other than Settings get nothing.

use std::time::Duration;
use ultar_bus::messages::folder_watch::{is_id, FolderAdded, Unwatch, Unwatched, Watch, Watching};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_svckit::testkit::{wait_until, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.folderwatch"
register = ["folders"]
publish = ["folders.added"]
subscribe = ["session.state", "account.removed"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "app.settings"
call = ["folders.watch", "folders.unwatch"]

[[rule]]
identity = "system.agentd"
subscribe = ["folders.added"]

[[rule]]
identity = "app.other"
call = []
"#;

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(10));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

struct Bench {
    world: World,
    _daemon: ultar_svckit::testkit::Daemon,
    root: std::path::PathBuf,
    inv: std::path::PathBuf,
    settings: Client,
}

fn bench(tag: &str) -> Bench {
    let world = World::new(
        tag,
        POLICY,
        &[
            "system.folderwatch",
            "app.settings",
            "system.agentd",
            "app.other",
        ],
    );
    let root = world.subdir("areas");
    let inv = root.join("documents/invoices");
    std::fs::create_dir_all(inv.join("sub")).unwrap();
    std::fs::write(inv.join("old.pdf"), "x").unwrap();
    let state = world.subdir("state");
    let daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-folderwatch"),
        "system.folderwatch",
        &[
            "--dir",
            state.to_str().unwrap(),
            "--root",
            root.to_str().unwrap(),
        ],
    );
    let settings = world.client("app.settings");
    Bench {
        world,
        _daemon: daemon,
        root,
        inv,
        settings,
    }
}

fn watch(b: &Bench, path: &std::path::Path) -> Watching {
    let asked = Watch {
        path: path.to_string_lossy().into_owned(),
    };
    call(&b.settings, &asked).unwrap()
}

/// What may be watched: a folder of the areas (the same id again), not one outside, not the
/// areas themselves; and only Settings asks. The id of the folder.
fn only_folders_of_the_areas(b: &Bench) -> String {
    let Watching::Id(id) = watch(b, &b.inv) else {
        panic!("not watched")
    };
    assert!(is_id(&id));
    assert_eq!(
        watch(b, &b.inv),
        Watching::Id(id.clone()),
        "same folder, same id"
    );
    let outside = b.world.subdir("outside");
    assert_eq!(watch(b, &outside), Watching::NotAllowed);
    assert_eq!(watch(b, &b.root), Watching::NotAllowed);
    let other = b.world.client("app.other");
    let asked = Watch {
        path: b.inv.to_string_lossy().into_owned(),
    };
    assert!(other.call(&asked, Duration::from_secs(5)).is_err());
    id
}

#[test]
fn a_new_file_in_a_watched_folder_is_told_by_its_id_alone() {
    let b = bench("folderwatch");
    // the client stays while its subscription is followed
    let helper = b.world.client("system.agentd");
    let added = helper.subscribe::<FolderAdded>().unwrap();
    let id = only_folders_of_the_areas(&b);
    // let it note what is there, then: a file below and a changed file are nothing new
    std::thread::sleep(Duration::from_secs(6));
    std::fs::write(b.inv.join("sub/deep.pdf"), "x").unwrap();
    std::fs::write(b.inv.join("old.pdf"), "changed").unwrap();
    assert!(
        added.recv_timeout(Duration::from_secs(7)).is_err(),
        "counter-check: nothing new"
    );
    // a new file directly in the folder: its id, nothing else
    std::fs::write(b.inv.join("new.pdf"), "x").unwrap();
    let mut told = None;
    assert!(wait_until(WAIT, || {
        told = added.try_recv().ok().flatten();
        told.is_some()
    }));
    assert_eq!(told, Some(FolderAdded { id: id.clone() }));
    // no longer watched: nothing more
    let unwatched = call(&b.settings, &Unwatch { id }).unwrap();
    assert_eq!(unwatched, Unwatched { ok: true });
    std::fs::write(b.inv.join("newer.pdf"), "x").unwrap();
    assert!(added.recv_timeout(Duration::from_secs(7)).is_err());
}

/// Each person has watches of their own, and with another person other files lie in the folder:
/// they are nothing new, nor are one's own when one comes back (OFFEN-PLAN 1.6).
#[test]
fn the_files_of_another_person_are_nothing_new() {
    let b = bench("folderwatch-person");
    let helper = b.world.client("system.agentd");
    let added = helper.subscribe::<FolderAdded>().unwrap();
    let longer_than_a_look = Duration::from_secs(7);
    let swap = |mine: &str, theirs: &str| {
        b.world.person_in_front(None);
        std::thread::sleep(Duration::from_millis(500));
        std::fs::rename(&b.inv, b.world.dir.join(mine)).unwrap();
        std::fs::rename(b.world.dir.join(theirs), &b.inv).unwrap();
    };
    b.world.person_in_front(Some("anna"));
    std::thread::sleep(Duration::from_millis(500));
    let Watching::Id(id) = watch(&b, &b.inv) else {
        panic!("not watched")
    };
    assert!(added.recv_timeout(longer_than_a_look).is_err());
    // the launcher put Bert's files there, then he is in front
    let his = b.world.subdir("bert");
    std::fs::write(his.join("his.pdf"), "x").unwrap();
    swap("anna", "bert");
    b.world.person_in_front(Some("bert"));
    assert!(
        added.recv_timeout(longer_than_a_look).is_err(),
        "Anna's watch"
    );
    let Watching::Id(own) = watch(&b, &b.inv) else {
        panic!("not watched")
    };
    assert_ne!(own, id, "a watch of his own");
    // Anna again: her files are the ones she left, a new one is told
    swap("bert", "anna");
    b.world.person_in_front(Some("anna"));
    assert!(
        added.recv_timeout(longer_than_a_look).is_err(),
        "nothing new"
    );
    std::fs::write(b.inv.join("new.pdf"), "x").unwrap();
    let told = added.recv_timeout(longer_than_a_look);
    assert_eq!(told.ok(), Some(FolderAdded { id }));
}
