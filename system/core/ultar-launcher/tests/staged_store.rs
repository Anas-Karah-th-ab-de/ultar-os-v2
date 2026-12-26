//! Release gate for the store packages (ignored by default):
//!   ULTAR_STORE_STAGING=<out dir of tools/release/build-apps.sh> \\
//!   cargo test -p ultar-launcher --test staged_store -- --ignored --nocapture
//! Every staged app (manifest + payload, as the release server signs them) is signed here
//! with test keys of the same roles, installed through the launcher and started: the id
//! fits its signer, the manifest passes, the payload is unpacked and holds the program the
//! manifest names. What passes here installs on a device once the release server signed it.
//! The catalogue's entry names the room the app takes then: the Store asks for it beforehand.

mod common;

use common::World;
use std::path::{Path, PathBuf};
use ultar_bus::messages::launcher::Role;

/// The room the catalogue made by build-apps.sh names for `id` (it has placeholders still, so it
/// is no TOML yet).
fn room_named(catalogue: &str, id: &str) -> Option<u64> {
    let of_app = |entry: &&str| entry.contains(&format!("\nid = \"{id}\"\n"));
    let entry = catalogue.split("\n[[app]]").find(of_app)?;
    let line = |l: &str| l.strip_prefix("size_installed = ")?.parse().ok();
    entry.lines().find_map(line)
}

/// The bytes of all files below `dir`, and how many files, folders and links there are.
fn held(dir: &Path) -> (u64, u64) {
    let entries = std::fs::read_dir(dir).unwrap().flatten();
    entries.fold((0, 1), |(bytes, count), entry| {
        let meta = entry.path().symlink_metadata().unwrap();
        let (more, inside) = match meta.is_dir() {
            true => held(&entry.path()),
            false => (meta.len(), 1),
        };
        (bytes + more, count + inside)
    })
}

/// The catalogue names the room of `id`, unpacked in `dir`, in whole blocks of 4 KiB: at least its
/// bytes, at most a block more for each thing in it.
fn assert_room(catalogue: &str, id: &str, dir: &Path) {
    let (bytes, things) = held(dir);
    let room = room_named(catalogue, id)
        .unwrap_or_else(|| panic!("{id}: the catalogue names no size_installed"));
    assert!(
        (bytes..=bytes + (things + 1) * 4096).contains(&room),
        "{id}: the catalogue names {room} bytes, unpacked are {bytes} in {things} things"
    );
}

#[test]
#[ignore = "needs ULTAR_STORE_STAGING (tools/release/build-apps.sh)"]
fn every_staged_store_package_installs_and_starts() {
    let staging = PathBuf::from(std::env::var("ULTAR_STORE_STAGING").expect("ULTAR_STORE_STAGING"));
    let mut world = World::new("staged");
    // store apps of KM Code Craft are `km-code-craft.<app>`: a store key of that name
    let store_key = world.another_key("keys", "km-code-craft");
    // without cells and groups: this checks the packages, the cell tests check the cells
    let config = world.config_text(&["ids", "cell", "groups", "net"], None);
    let launcher = world.open(&config);
    let list = std::fs::read_to_string(staging.join("apps.tsv")).expect("apps.tsv");
    let catalogue =
        std::fs::read_to_string(staging.join("ultar-catalog.in.toml")).expect("the catalogue");
    let mut count = 0;
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, version, role, stem] = fields[..] else {
            panic!("apps.tsv line: {line}");
        };
        let manifest = std::fs::read_to_string(staging.join(format!("{stem}.manifest.toml")))
            .unwrap_or_else(|e| panic!("{stem}: manifest: {e}"));
        let payload = std::fs::read(staging.join(format!("{stem}.payload.tar.gz")))
            .unwrap_or_else(|e| panic!("{stem}: payload: {e}"));
        let src = world.path(&format!("staged-{id}"));
        std::fs::create_dir_all(&src).unwrap();
        ultar_pkg::unpack_app_payload(&payload, &src, ultar_pkg::PayloadLimits::APP)
            .unwrap_or_else(|e| panic!("{stem}: payload refused: {e}"));
        let package = match role {
            "system" => world.sign_dir(stem, &manifest, &src, true),
            "store" => world.sign_dir_with(stem, &manifest, &src, &store_key),
            other => panic!("{stem}: role {other}"),
        };
        let reply = launcher
            .install(&package)
            .unwrap_or_else(|e| panic!("{stem}: install refused: {e:?}"));
        assert_eq!(reply.app, id, "{stem}");
        let expected = if role == "system" {
            "app.system"
        } else {
            "app.standard"
        };
        assert_eq!(reply.profile, expected, "{stem}");
        let info = ultar_pkg::info(std::path::Path::new(&package)).unwrap();
        assert_eq!(info.version, version, "{stem}");
        let rel = info.exec.strip_prefix("/app/").unwrap_or_else(|| {
            panic!("{stem}: exec {} is not a program of the package", info.exec)
        });
        assert!(
            world.path(&format!("programs/{id}/{rel}")).is_file(),
            "{stem}: {rel} was not unpacked"
        );
        assert_room(&catalogue, id, &world.path(&format!("programs/{id}")));
        let started = launcher.start(id, Role::Ui, None);
        assert!(started.is_ok(), "{stem}: start: {started:?}");
        println!("STAGED {stem}: installed as {expected}, program {rel}, started");
        count += 1;
    }
    assert!(count > 0, "no staged apps");
}
