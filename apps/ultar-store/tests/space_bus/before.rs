//! OFFEN-PLAN 2.14 on the real bus: the Store asks for room before it loads, and a cancelled
//! installation that waited for room leaves no package (helpers of `space_bus.rs`).

use super::*;

/// A source that counts the downloads it is asked for.
struct Counting(Arc<Mutex<u32>>);

impl CatalogSource for Counting {
    fn name(&self) -> String {
        "counting".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }

    fn ensure_package(
        &self,
        _path: &std::path::Path,
        _watch: &mut PackageWatch<'_>,
    ) -> Result<(), SourceError> {
        *lock(&self.0) += 1;
        Ok(())
    }
}

/// OFFEN-PLAN 2.14: with the catalogue's `size_installed` the Store asks the launcher for the
/// free bytes before it downloads; too little room is "no space" at once – nothing loaded,
/// nothing installed. Counter-check: with room (or without a figure) it loads and installs.
#[test]
fn too_little_room_is_known_before_the_download() {
    let (broker, path) = bus("before-download");
    let freed = Arc::new(Mutex::new(Vec::new()));
    serve(connect(&path, "system.launcher"), Arc::clone(&freed));
    let loads = Arc::new(Mutex::new(0));
    let backend = SystemBackend::with_client(
        Arc::new(Counting(Arc::clone(&loads))),
        connect(&path, "app.store"),
    )
    .with_install_limits(LIMITS);
    let with_needs = |needs| Command::Install {
        app: "media".into(),
        path: "/cache/media.uap".into(),
        catalog_permissions: Some(vec!["files".into(), "network".into()]),
        needs,
    };
    // the double has 5000 bytes free and keeps 64 in reserve
    let events = run(&backend, with_needs(Some(10_000)));
    assert_eq!(
        outcome(&events),
        Some(Err(StoreError::Backend(BackendError::NoSpace {
            required: Some(10_064),
            available: Some(5_000),
        })))
    );
    assert_eq!(*lock(&loads), 0, "nothing was downloaded");
    // just enough room: loaded and installed
    assert_eq!(
        outcome(&run(&backend, with_needs(Some(4_936)))),
        Some(Ok(()))
    );
    assert_eq!(*lock(&loads), 1);
    // no figure in the catalogue: nothing asked, the launcher's own check decides
    assert_eq!(outcome(&run(&backend, with_needs(None))), Some(Ok(())));
    assert_eq!(*lock(&loads), 2);
    drop(broker);
}

/// OFFEN-PLAN 2.14: cancelling in the no-space surface removes the package the installation
/// waited with from the Store's folder at once; a package outside that folder stays.
#[test]
fn a_cancelled_installation_that_waited_for_room_leaves_no_package() {
    let tmp = tempfile::tempdir().unwrap();
    let full = tmp.path().join("full.uap");
    std::fs::write(&full, vec![0u8; 900]).unwrap();
    let (_broker, backend, _) = world("cancel-blocked");
    let backend = backend.with_package_cache(tmp.path());
    let cancel = || Command::CancelOp {
        kind: ultar_store::state::OpKind::Install,
    };
    // counter-check: a package outside the Store's folder is never removed
    let elsewhere = tempfile::tempdir().unwrap();
    let stick = elsewhere.path().join("full.uap");
    std::fs::write(&stick, b"x").unwrap();
    run(&backend, install(&stick.display().to_string()));
    run(&backend, cancel());
    assert!(stick.exists());
    // the Store's own package that waited for room goes with the cancel
    let events = run(&backend, install(&full.display().to_string()));
    assert!(matches!(
        outcome(&events),
        Some(Err(StoreError::Backend(BackendError::NoSpace { .. })))
    ));
    assert!(full.exists(), "kept while the installation waits");
    run(&backend, cancel());
    assert!(!full.exists());
}
