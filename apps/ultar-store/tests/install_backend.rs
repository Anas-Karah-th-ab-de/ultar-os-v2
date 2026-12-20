//! The real backend installing an app package: what it reports while the source loads the
//! file, after a cancel and when the disk ran full (no bus here: the launcher's part
//! honestly answers "no launcher").
#![cfg(feature = "bus")]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
use ultar_store::component::OpPhase;
use ultar_store::error::{BackendError, SourceError, StoreError};
use ultar_store::source::{CatalogSource, LoadedCatalog, PackageWatch};

/// What the source double does with one download.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    /// Loads the file in two halves.
    Loads,
    /// The file is there already: nothing is loaded.
    Present,
    /// The disk runs full after the first half.
    Full,
    /// The connection breaks after the first half.
    Breaks,
    /// The person cancels after the first half; the source stops at the next block.
    Cancelled,
}

struct Source {
    script: Script,
    cancel: Arc<AtomicBool>,
}

impl CatalogSource for Source {
    fn name(&self) -> String {
        "double".into()
    }

    fn load(&self) -> Result<LoadedCatalog, SourceError> {
        Err(SourceError::Unreadable)
    }

    fn ensure_package(
        &self,
        _path: &Path,
        watch: &mut PackageWatch<'_>,
    ) -> Result<(), SourceError> {
        if self.script == Script::Present {
            return Ok(());
        }
        let mut tell = |share: f32| {
            if let Some(progress) = watch.progress.as_mut() {
                progress(share);
            }
        };
        tell(0.5);
        match self.script {
            Script::Full => {
                watch.disk_full = true;
                Err(SourceError::Unreadable)
            }
            Script::Breaks => Err(SourceError::Unreadable),
            Script::Cancelled => {
                self.cancel.store(true, Ordering::SeqCst);
                assert!(watch.cancelled(), "the backend hands its stop flag over");
                Err(SourceError::Unreadable)
            }
            Script::Loads | Script::Present => {
                tell(1.0);
                Ok(())
            }
        }
    }
}

/// Runs one install of `media` and answers the events.
fn install(script: Script) -> Vec<StoreEvent> {
    let cancel = Arc::new(AtomicBool::new(false));
    let source = Arc::new(Source {
        script,
        cancel: Arc::clone(&cancel),
    });
    let backend = SystemBackend::offline(source).with_cancel_flag(cancel);
    let mut events = Vec::new();
    backend.run(
        Command::Install {
            app: "media".into(),
            path: "/cache/media.uap".into(),
            catalog_permissions: Some(Vec::new()),
            needs: None,
        },
        &mut |e| events.push(e),
    );
    events
}

fn progress(percent: Option<f32>) -> StoreEvent {
    StoreEvent::Progress {
        app: "media".into(),
        percent,
    }
}

/// The part that names itself before its percent.
fn part(phase: OpPhase) -> StoreEvent {
    StoreEvent::Phase {
        app: "media".into(),
        phase,
    }
}

fn done(error: StoreError) -> StoreEvent {
    StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(error),
    }
}

#[test]
fn each_part_names_itself_before_its_percent() {
    // the download names itself once, with its first share; the launcher's part takes
    // the download's number back by naming itself
    assert_eq!(
        install(Script::Loads),
        [
            part(OpPhase::Download),
            progress(Some(0.5)),
            progress(Some(1.0)),
            part(OpPhase::Unpack),
            done(BackendError::NoLauncher.into()),
        ]
    );
}

#[test]
fn a_file_that_is_there_names_no_download() {
    assert_eq!(
        install(Script::Present),
        [part(OpPhase::Unpack), done(BackendError::NoLauncher.into())]
    );
}

#[test]
fn a_full_disk_is_named_as_such() {
    assert_eq!(
        install(Script::Full),
        [
            part(OpPhase::Download),
            progress(Some(0.5)),
            done(BackendError::DiskFull.into())
        ]
    );
}

#[test]
fn a_broken_download_keeps_the_source_error() {
    assert_eq!(
        install(Script::Breaks),
        [
            part(OpPhase::Download),
            progress(Some(0.5)),
            done(SourceError::Unreadable.into())
        ]
    );
}

#[test]
fn after_a_cancel_nothing_is_installed_and_nothing_is_reported() {
    assert_eq!(
        install(Script::Cancelled),
        [part(OpPhase::Download), progress(Some(0.5))]
    );
}

/// A file in `dir` that nobody touched for `age`.
fn aged(dir: &Path, name: &str, age: std::time::Duration) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, b"package").unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() - age)
        .unwrap();
    path
}

#[test]
fn a_failed_installation_keeps_the_package_and_the_start_sweeps_what_was_left_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let hour = std::time::Duration::from_secs(60 * 60);
    let loaded = aged(tmp.path(), "media.uap", hour);
    let left = aged(tmp.path(), "left.uap", 30 * hour);
    let broken = aged(tmp.path(), "broken.uap.part", 30 * hour);
    let source = Arc::new(Source {
        script: Script::Present,
        cancel: Arc::default(),
    });
    let backend = SystemBackend::offline(source).with_package_cache(tmp.path());
    // the launcher's part fails (no launcher here): the package stays for the next try
    let mut events = Vec::new();
    let cmd = Command::Install {
        app: "media".into(),
        path: loaded.display().to_string(),
        catalog_permissions: Some(Vec::new()),
        needs: None,
    };
    backend.run(cmd, &mut |e| events.push(e));
    assert_eq!(events.last(), Some(&done(BackendError::NoLauncher.into())));
    assert!(loaded.exists());
    // the start of the Store: only what was left for more than a day goes
    assert_eq!(backend.sweep_package_cache(), 14);
    assert!(loaded.exists() && !left.exists() && !broken.exists());
}

#[test]
fn the_stores_own_packages_are_offered_and_freed_without_a_launcher() {
    let tmp = tempfile::tempdir().unwrap();
    let minute = std::time::Duration::from_secs(60);
    let package = aged(tmp.path(), "other.uap", minute);
    let source = Arc::new(Source {
        script: Script::Present,
        cancel: Arc::default(),
    });
    let backend = SystemBackend::offline(source).with_package_cache(tmp.path());
    let run = |cmd| {
        let mut events = Vec::new();
        backend.run(cmd, &mut |e| events.push(e));
        events
    };
    let line = ultar_store::state::FreeEntry {
        id: "store-packages".into(),
        size: Some(7),
        selected: true,
    };
    let ask = || Command::FreeItems {
        for_app: Some("media".into()),
        needs: None,
    };
    assert_eq!(run(ask()), [StoreEvent::FreeItems(vec![line], None, None)]);
    // only the Store's line is chosen: no launcher is needed to free it
    let go = Command::Free {
        ids: vec!["store-packages".into()],
        resume: Some("media".into()),
    };
    let freed = StoreEvent::Freed {
        freed: 7,
        resumed: Some("media".into()),
    };
    assert_eq!(run(go), [freed]);
    assert!(!package.exists());
    assert_eq!(run(ask()), [StoreEvent::FreeItems(Vec::new(), None, None)]);
}
