//! The page "Offline sources" names a stick as every other app does: by its label, or by what it
//! is and how big – never by its folder, which has the kernel's name (test device, 25.12.2026).
//! What the drives are tells the drive service, asked over a real bus under the shipped policy.

#![cfg(feature = "bus")]

mod common;

use common::{dark, ready_store, Scene, WIDE};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::volumes::{DriveKind, Mounted, VolumesState};
use ultar_bus::{Broker, Client, ClientOptions, FixedIdentity, Identity, Policy};
use ultar_store::action::{Command, StoreAction, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::error::SourceError;
use ultar_store::source::{CatalogSource, FoundSource, LoadedCatalog, CATALOG_FILE};
use ultar_store::state::Area;
use ultar_ui::Lang;

struct Nothing;

impl CatalogSource for Nothing {
    fn name(&self) -> String {
        "double".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }
}

struct World {
    _broker: Broker,
    backend: SystemBackend,
    volumed: Client,
    dir: tempfile::TempDir,
}

/// The bus, the Store's backend and drives mounted in `folders`, a catalogue in each.
fn world(folders: &[&str]) -> World {
    let dir = tempfile::tempdir().unwrap();
    for folder in folders {
        let drive = dir.path().join("removable").join(folder);
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::write(drive.join(CATALOG_FILE), "x").unwrap();
    }
    let policy =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../rootfs/etc/ultar/bus-policy.toml");
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let (drives, store) = (dir.path().join("volumed"), dir.path().join("store"));
    let broker = Broker::builder(Policy::load(&policy).unwrap())
        .listen(&drives, fixed("system.volumed"))
        .listen(&store, fixed("app.store"))
        .start()
        .unwrap();
    let connect = |path: &Path| Client::connect(path, ClientOptions::named("test")).unwrap();
    let backend = SystemBackend::with_client(Arc::new(Nothing), connect(&store))
        .with_media_dir(dir.path().join("removable"));
    World {
        _broker: broker,
        backend,
        volumed: connect(&drives),
        dir,
    }
}

fn drive(folder: &str, kind: DriveKind, label: &str) -> Mounted {
    Mounted {
        id: format!("kern:{folder}"),
        name: folder.into(),
        uri: format!("file:///media/{folder}"),
        kind,
        label: label.into(),
        size_bytes: 32 << 30,
        ..Mounted::default()
    }
}

fn found(w: &World) -> Vec<FoundSource> {
    let mut sources = None;
    w.backend.run(Command::DiscoverSources, &mut |event| {
        if let StoreEvent::Sources(list) = event {
            sources = Some(list);
        }
    });
    sources.expect("an answer")
}

/// What stands on the page for `sources`.
fn page(sources: Vec<FoundSource>) -> Vec<String> {
    let mut store = ready_store();
    store.act(StoreAction::Area(Area::OfflineSources));
    store.event(StoreEvent::Sources(sources));
    Scene::new(store, Lang::En, dark(), WIDE).a11y_texts()
}

fn says(page: &[String], name: &str) -> bool {
    page.iter().any(|text| text.contains(name))
}

#[test]
fn a_source_has_the_name_of_its_drive_and_a_start_partition_is_none() {
    let w = world(&["usb0-2048", "sd0-8192", "usb1-34", "nvme0n1-2048"]);
    let state = VolumesState {
        mounted: vec![
            drive("nvme0n1-2048", DriveKind::Disk, ""),
            drive("sd0-8192", DriveKind::Card, ""),
            drive("usb0-2048", DriveKind::Usb, "WERKZEUG"),
        ],
        boot: vec![drive("usb1-34", DriveKind::Usb, "ULTAR-EFI")],
        ..VolumesState::default()
    };
    w.volumed.publish(&state).unwrap();
    let found = found(&w);
    let folders: Vec<_> = found.iter().map(|s| s.dir.file_name().unwrap()).collect();
    assert_eq!(folders, ["nvme0n1-2048", "sd0-8192", "usb0-2048"]);
    let page = page(found);
    for name in ["WERKZEUG", "Memory card 32.0 GB", "Disk 32.0 GB"] {
        assert!(says(&page, name), "{name}: {page:?}");
    }
    for name in ["usb", "sd0", "nvme", "ULTAR-EFI"] {
        assert!(!says(&page, name), "{name}: {page:?}");
    }
}

/// A drive is mounted a moment before the service tells of it: the page that looked in between
/// still gets its name.
#[test]
fn a_drive_that_is_told_of_a_moment_later_has_its_name() {
    let w = world(&["usb0-2048"]);
    w.volumed.publish(&VolumesState::default()).unwrap();
    let later = w.volumed.clone();
    let teller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        let state = VolumesState {
            mounted: vec![drive("usb0-2048", DriveKind::Usb, "WERKZEUG")],
            ..VolumesState::default()
        };
        later.publish(&state).unwrap();
    });
    let page = page(found(&w));
    teller.join().unwrap();
    assert!(says(&page, "WERKZEUG"), "{page:?}");
}

/// Without a word of the drive service the page is there all the same, after a short wait.
#[test]
fn without_the_drive_service_a_source_lies_on_some_usb_drive() {
    let w = world(&["usb0-2048"]);
    let asked = Instant::now();
    let sources = found(&w);
    assert!(asked.elapsed() < Duration::from_secs(5));
    assert_eq!(sources.len(), 1);
    let page = page(sources);
    assert!(says(&page, "USB drive"), "{page:?}");
    assert!(!says(&page, "usb0"), "{page:?}");
    // nothing plugged in: nobody waits for anything
    std::fs::remove_dir_all(w.dir.path().join("removable")).unwrap();
    let asked = Instant::now();
    assert!(found(&w).is_empty());
    assert!(asked.elapsed() < Duration::from_millis(900));
}
