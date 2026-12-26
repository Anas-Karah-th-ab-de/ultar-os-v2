//! The file broker (OFFEN-PLAN 9.5, B34): the separated areas of the apps and the person's
//! shares, through the launcher itself – owner checks, hidden data only with "all data", no
//! link followed, copies for apps, what a paired device may see.

mod common;

use common::World;
use std::io::Read;
use ultar_bus::messages::launcher::{ItemKind, PeerList, PeerTicket, PlaceList, PlaceOpen};
use ultar_launcher::handover::Refusal;

const FILES: &str = "app.files";

fn names(items: &[ultar_bus::messages::launcher::Listed]) -> Vec<String> {
    items.iter().map(|l| l.name.clone()).collect()
}

fn setup(tag: &str) -> (World, std::sync::Arc<ultar_launcher::launcher::Launcher>) {
    let mut world = World::new(tag);
    let accept: &[&str] = &["ids", "cell", "groups", "net"];
    let text = format!(
        "{}areas_root = \"{}\"\n",
        world.config_text(accept, None),
        world.path("areas").display()
    );
    for area in ["documents", "downloads", "trash"] {
        std::fs::create_dir_all(world.path("areas").join(area)).unwrap();
    }
    let launcher = world.open(&text);
    launcher
        .install(&world.package("store.notes", "1.0.0", "", false))
        .unwrap();
    launcher
        .install(&world.package("sysapp", "1.0.0", "", true))
        .unwrap();
    let data = world.path("appdata/store.notes");
    std::fs::create_dir_all(data.join("Notes")).unwrap();
    std::fs::create_dir_all(data.join(".config")).unwrap();
    std::fs::write(data.join("Notes/a.txt"), b"hello").unwrap();
    std::fs::write(data.join(".config/secret"), b"token").unwrap();
    std::os::unix::fs::symlink("/etc/passwd", data.join("Notes/pw")).unwrap();
    // as root the app has a user of its own: its data belongs to it (what the broker checks)
    let uid = launcher
        .list()
        .into_iter()
        .find(|a| a.app == "store.notes")
        .map(|a| a.uid)
        .unwrap();
    if common::root() {
        for path in [
            "",
            "Notes",
            "Notes/a.txt",
            "Notes/pw",
            ".config",
            ".config/secret",
        ] {
            std::os::unix::fs::lchown(data.join(path), Some(uid), Some(uid)).unwrap();
        }
    }
    (world, launcher)
}

fn list(app: &str, folders: &[&str], all: bool) -> PlaceList {
    PlaceList {
        app: app.into(),
        folders: folders.iter().map(|s| (*s).to_owned()).collect(),
        all,
    }
}

#[test]
fn areas_show_the_files_of_the_app_and_all_data_only_when_opened() {
    let (_world, launcher) = setup("places-areas");
    let areas = launcher.place_areas(FILES);
    let apps: Vec<&str> = areas.areas.iter().map(|a| a.app.as_str()).collect();
    assert_eq!(apps, ["store.notes"], "a system app is no separated area");
    assert_eq!(areas.all_seconds, 0);
    let top = launcher
        .place_list(FILES, &list("store.notes", &[], false))
        .unwrap();
    assert_eq!(names(&top), ["Notes"], "no hidden data by default");
    let notes = launcher
        .place_list(FILES, &list("store.notes", &["Notes"], false))
        .unwrap();
    assert_eq!(names(&notes), ["a.txt", "pw"]);
    assert_eq!(notes[1].kind, ItemKind::Link);
    // all data: refused until an administrator confirmed it
    assert_eq!(
        launcher.place_list(FILES, &list("store.notes", &[], true)),
        Err(Refusal::Invalid)
    );
    assert!(launcher.places_all_confirmed(FILES) > 0);
    let all = launcher
        .place_list(FILES, &list("store.notes", &[], true))
        .unwrap();
    assert_eq!(names(&all), [".config", "Notes"]);
    // only for that caller
    assert!(launcher
        .place_list("app.other", &list("store.notes", &[], true))
        .is_err());
    launcher.places_all_end(FILES);
    assert!(launcher
        .place_list(FILES, &list("store.notes", &[".config"], true))
        .is_err());
    // a system app's data and an unknown app are never an area
    assert!(launcher
        .place_list(FILES, &list("sysapp", &[], false))
        .is_err());
    assert!(launcher
        .place_list(FILES, &list("nobody", &[], false))
        .is_err());
    assert!(launcher
        .place_list(FILES, &list("store.notes", &[".."], false))
        .is_err());
}

#[test]
fn a_file_of_an_area_is_handed_over_open_never_through_a_link() {
    let (_world, launcher) = setup("places-open");
    let open = |name: &str, folders: &[&str], all: bool| {
        launcher.place_open(
            FILES,
            &PlaceOpen {
                app: "store.notes".into(),
                folders: folders.iter().map(|s| (*s).to_owned()).collect(),
                name: name.into(),
                all,
            },
        )
    };
    let (mut file, reply) = open("a.txt", &["Notes"], false).unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    assert_eq!((text.as_str(), reply.size), ("hello", 5));
    assert!(
        open("pw", &["Notes"], false).is_err(),
        "a link is never opened"
    );
    assert!(open("secret", &[".config"], false).is_err());
    assert!(
        open("Notes", &[], false).is_err(),
        "a folder is never handed over"
    );
    launcher.places_all_confirmed(FILES);
    assert!(open("secret", &[".config"], true).is_ok());
}

#[test]
fn a_share_for_an_app_is_a_read_only_copy_that_ends_with_the_share() {
    let (world, launcher) = setup("places-share");
    let src = world.path("areas/documents/Verträge");
    std::fs::create_dir_all(src.join("Anlagen")).unwrap();
    std::fs::write(src.join("x.pdf"), b"pdf").unwrap();
    std::fs::write(src.join("Anlagen/y.txt"), b"y").unwrap();
    std::fs::write(src.join(".hidden"), b"h").unwrap();
    let place = "files://documents/Vertr%C3%A4ge";
    assert!(
        launcher.share_add(FILES, place, "app:sysapp").is_err(),
        "no area"
    );
    assert!(launcher
        .share_add(FILES, "files://trash/x", "app:store.notes")
        .is_err());
    let id = launcher.share_add(FILES, place, "app:store.notes").unwrap();
    let copy = world.path("appdata/store.notes/Freigegeben/Verträge");
    assert_eq!(std::fs::read(copy.join("x.pdf")).unwrap(), b"pdf");
    assert_eq!(std::fs::read(copy.join("Anlagen/y.txt")).unwrap(), b"y");
    assert!(!copy.join(".hidden").exists());
    let shares = launcher.share_list();
    assert_eq!(shares.len(), 1);
    assert!(shares[0].folder);
    assert_eq!(shares[0].target, "app:store.notes");
    // the table survives the launcher
    let kept = std::fs::read_to_string(world.path("state/shares")).unwrap();
    assert!(kept.contains(&id));
    assert!(launcher.share_remove(FILES, &id));
    assert!(!copy.exists(), "the copy goes with the share");
    assert!(launcher.share_list().is_empty());
    assert!(!launcher.share_remove(FILES, &id));
}

#[test]
fn sharing_again_gives_the_app_the_item_as_it_is_now() {
    let (world, launcher) = setup("places-share-again");
    let src = world.path("areas/documents/Angebot");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.txt"), b"alt").unwrap();
    std::fs::write(src.join("weg.txt"), b"weg").unwrap();
    let place = "files://documents/Angebot";
    let id = launcher.share_add(FILES, place, "app:store.notes").unwrap();
    std::fs::write(src.join("a.txt"), b"neu").unwrap();
    std::fs::write(src.join("b.txt"), b"b").unwrap();
    std::fs::remove_file(src.join("weg.txt")).unwrap();
    let again = launcher.share_add(FILES, place, "app:store.notes").unwrap();
    assert_eq!((again, launcher.share_list().len()), (id.clone(), 1));
    // under the name the app knows, and nothing beside it
    let shared = world.path("appdata/store.notes/Freigegeben");
    let items: Vec<_> = std::fs::read_dir(&shared).unwrap().flatten().collect();
    assert_eq!(items.len(), 1);
    let copy = shared.join("Angebot");
    assert_eq!(std::fs::read(copy.join("a.txt")).unwrap(), b"neu");
    assert_eq!(std::fs::read(copy.join("b.txt")).unwrap(), b"b");
    assert!(!copy.join("weg.txt").exists());
    assert!(launcher.share_remove(FILES, &id) && !copy.exists());
    // a paired device reads the item itself: one share, not two of the same
    let first = launcher.share_add(FILES, place, "mesh:dev1").unwrap();
    assert_eq!(
        launcher.share_add(FILES, place, "mesh:dev1").unwrap(),
        first
    );
    assert_eq!(launcher.share_list().len(), 1);
}

/// (G1, 2026-12-26: a share outlived "End pairing"; paired again, the device had it again.)
#[test]
fn what_was_shared_with_a_device_ends_with_the_pairing() {
    let (world, launcher) = setup("places-parting");
    std::fs::write(world.path("areas/documents/plan.txt"), b"plan").unwrap();
    let place = "files://documents/plan.txt";
    for target in ["mesh:dev1", "mesh:dev2", "app:store.notes"] {
        launcher.share_add(FILES, place, target).unwrap();
    }
    let targets = || -> Vec<String> {
        let shares = launcher.share_list().into_iter();
        shares.map(|s| s.target).collect()
    };
    let gone = || launcher.peer_gone("system.mesh", &["dev1".into(), "dev9".into()]);
    // the disk refuses: it is over at once, but not said to be, for a restart would bring it back
    let table = world.path("state/shares");
    let kept = std::fs::read(&table).unwrap();
    std::fs::remove_file(&table).unwrap();
    std::fs::create_dir(&table).unwrap();
    assert_eq!(gone(), Err(Refusal::Storage));
    assert_eq!(targets(), ["mesh:dev2", "app:store.notes"]);
    std::fs::remove_dir(&table).unwrap();
    std::fs::write(&table, kept).unwrap();
    // asked again: now the file says the same
    assert_eq!(gone(), Ok(0));
    assert_eq!(targets(), ["mesh:dev2", "app:store.notes"]);
    let text = std::fs::read_to_string(&table).unwrap();
    assert!(!text.contains("dev1") && text.contains("dev2"));
    let asks = PeerList {
        device: "dev1".into(),
        path: Vec::new(),
    };
    let sees = launcher.peer_list("system.mesh", &asks).unwrap();
    assert!(sees.is_empty(), "paired again it begins with nothing");
    assert_eq!(gone(), Ok(0));
}

#[test]
fn a_paired_device_sees_only_what_is_shared_with_it() {
    let (world, launcher) = setup("places-peer");
    let src = world.path("areas/documents/Fotos");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.png"), b"png").unwrap();
    std::fs::write(world.path("areas/documents/geheim.txt"), b"g").unwrap();
    launcher
        .share_add(FILES, "files://documents/Fotos", "mesh:dev1")
        .unwrap();
    let peer = |device: &str, path: &[&str]| PeerList {
        device: device.into(),
        path: path.iter().map(|s| (*s).to_owned()).collect(),
    };
    let top = launcher
        .peer_list("system.mesh", &peer("dev1", &[]))
        .unwrap();
    assert_eq!(names(&top), ["Fotos"]);
    assert_eq!(top[0].kind, ItemKind::Folder);
    assert!(launcher
        .peer_list("system.mesh", &peer("dev2", &[]))
        .unwrap()
        .is_empty());
    let inside = launcher
        .peer_list("system.mesh", &peer("dev1", &["Fotos"]))
        .unwrap();
    assert_eq!(names(&inside), ["a.png"]);
    assert!(launcher
        .peer_list("system.mesh", &peer("dev1", &["geheim.txt"]))
        .is_err());
    assert!(launcher
        .peer_list("system.mesh", &peer("dev2", &["Fotos"]))
        .is_err());
    let ticket = |device: &str, path: &[&str]| {
        launcher.peer_ticket(
            "system.mesh",
            &PeerTicket {
                device: device.into(),
                path: path.iter().map(|s| (*s).to_owned()).collect(),
            },
        )
    };
    let t = ticket("dev1", &["Fotos", "a.png"]).unwrap();
    assert_eq!((t.ticket.len(), t.name.as_str()), (32, "a.png"));
    assert!(ticket("dev2", &["Fotos", "a.png"]).is_err());
    assert!(ticket("dev1", &["Fotos", "..", "geheim.txt"]).is_err());
    assert!(
        ticket("dev1", &["Fotos"]).is_err(),
        "a folder gets no ticket"
    );
}
