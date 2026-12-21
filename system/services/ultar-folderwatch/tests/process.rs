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

#[test]
fn a_new_file_in_a_watched_folder_is_told_by_its_id_alone() {
    let world = World::new(
        "folderwatch",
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
    let _daemon = world.spawn(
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
    let helper = world.client("system.agentd");
    let added = helper.subscribe::<FolderAdded>().unwrap();
    let watch = |path: &std::path::Path| {
        call(
            &settings,
            &Watch {
                path: path.to_string_lossy().into_owned(),
            },
        )
        .unwrap()
    };
    let Watching::Id(id) = watch(&inv) else {
        panic!("not watched")
    };
    assert!(is_id(&id));
    assert_eq!(
        watch(&inv),
        Watching::Id(id.clone()),
        "same folder, same id"
    );
    // outside the areas, the areas themselves: refused
    let outside = world.subdir("outside");
    assert_eq!(watch(&outside), Watching::NotAllowed);
    assert_eq!(watch(&root), Watching::NotAllowed);
    // nobody but Settings asks
    let other = world.client("app.other");
    let refused = other.call(
        &Watch {
            path: inv.to_string_lossy().into_owned(),
        },
        Duration::from_secs(5),
    );
    assert!(refused.is_err());
    // let it note what is there, then: a file below and a changed file are nothing new
    std::thread::sleep(Duration::from_secs(6));
    std::fs::write(inv.join("sub/deep.pdf"), "x").unwrap();
    std::fs::write(inv.join("old.pdf"), "changed").unwrap();
    assert!(
        added.recv_timeout(Duration::from_secs(7)).is_err(),
        "counter-check: nothing new"
    );
    // a new file directly in the folder: its id, nothing else
    std::fs::write(inv.join("new.pdf"), "x").unwrap();
    let mut told = None;
    assert!(wait_until(WAIT, || {
        told = added.try_recv().ok().flatten();
        told.is_some()
    }));
    assert_eq!(told, Some(FolderAdded { id: id.clone() }));
    // no longer watched: nothing more
    assert_eq!(
        call(&settings, &Unwatch { id: id.clone() }).unwrap(),
        Unwatched { ok: true }
    );
    std::fs::write(inv.join("newer.pdf"), "x").unwrap();
    assert!(added.recv_timeout(Duration::from_secs(7)).is_err());
}
