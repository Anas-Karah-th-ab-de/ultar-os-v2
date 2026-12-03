//! The real backend installing an app package: what it reports while the source loads the
//! file, after a cancel and when the disk ran full (no bus here: the launcher's part
//! honestly answers "no launcher").
#![cfg(feature = "bus")]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use ultar_store::action::{Command, StoreEvent};
use ultar_store::backend::{Backend, SystemBackend};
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

fn done(error: StoreError) -> StoreEvent {
    StoreEvent::OperationDone {
        app: "media".into(),
        result: Err(error),
    }
}

#[test]
fn the_loaded_share_is_reported_and_taken_back_before_the_launcher() {
    assert_eq!(
        install(Script::Loads),
        [
            progress(Some(0.5)),
            progress(Some(1.0)),
            progress(None),
            done(BackendError::NoLauncher.into()),
        ]
    );
}

#[test]
fn a_file_that_is_there_reports_no_percent() {
    assert_eq!(
        install(Script::Present),
        [done(BackendError::NoLauncher.into())]
    );
}

#[test]
fn a_full_disk_is_named_as_such() {
    assert_eq!(
        install(Script::Full),
        [progress(Some(0.5)), done(BackendError::DiskFull.into())]
    );
}

#[test]
fn a_broken_download_keeps_the_source_error() {
    assert_eq!(
        install(Script::Breaks),
        [progress(Some(0.5)), done(SourceError::Unreadable.into())]
    );
}

#[test]
fn after_a_cancel_nothing_is_installed_and_nothing_is_reported() {
    assert_eq!(install(Script::Cancelled), [progress(Some(0.5))]);
}
