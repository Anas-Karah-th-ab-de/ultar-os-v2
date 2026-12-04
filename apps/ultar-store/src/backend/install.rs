//! Installing one app package: the source's download, then the launcher's part, and what
//! happens to the loaded package file afterwards.

use super::{bus_error, SystemBackend};
use crate::action::StoreEvent;
use crate::component::OpPhase;
use crate::error::{BackendError, StoreError};
use crate::source::PackageWatch;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

impl SystemBackend {
    /// Installs one package. The online source downloads it first and checks it against the
    /// digest its signed catalogue pins; the loaded share is reported while it comes. The
    /// launcher then verifies the package signature (ultar-pkg): a refused package answers
    /// ERROR_PACKAGE_REFUSED and nothing is written; a device without room for it answers
    /// ERROR_NO_SPACE. Each part names itself before its percent ([`StoreEvent::Phase`]:
    /// the download when it really loads, then the launcher's check and unpacking), which
    /// also takes the number of the part before back. After a cancel nothing is installed
    /// and nothing is reported (the model already took the operation away).
    pub(super) fn run_install(&self, app: String, path: String, send: &mut dyn FnMut(StoreEvent)) {
        use std::sync::atomic::Ordering;
        let phase = |phase| StoreEvent::Phase {
            app: app.clone(),
            phase,
        };
        let (fetched, disk_full) = {
            let mut loading = false;
            let mut progress = |share: f32| {
                if !std::mem::replace(&mut loading, true) {
                    send(phase(OpPhase::Download));
                }
                send(StoreEvent::Progress {
                    app: app.clone(),
                    percent: Some(share),
                });
            };
            let mut watch = PackageWatch {
                cancel: Some(&self.cancel),
                progress: Some(&mut progress),
                disk_full: false,
            };
            let fetched = self
                .source_now()
                .ensure_package(Path::new(&path), &mut watch);
            (fetched, watch.disk_full)
        };
        if self.cancel.load(Ordering::Relaxed) {
            return;
        }
        let result = match fetched {
            Ok(()) => {
                send(phase(OpPhase::Unpack));
                self.install_package(&app, &path, send)
                    .map_err(StoreError::Backend)
            }
            Err(_) if disk_full => Err(StoreError::Backend(BackendError::DiskFull)),
            Err(e) => Err(StoreError::Source(e)),
        };
        self.settle_package(Path::new(&path), &result);
        send(StoreEvent::OperationDone { app, result });
    }

    /// The launcher's part of an installation, with its share of the work as the percent.
    fn install_package(
        &self,
        app: &str,
        package: &str,
        send: &mut dyn FnMut(StoreEvent),
    ) -> Result<(), BackendError> {
        let bus = self.bus.as_ref().ok_or(BackendError::NoLauncher)?;
        let mut step = |share: f32| {
            send(StoreEvent::Progress {
                app: app.to_owned(),
                percent: Some(share),
            });
        };
        crate::space::install_followed(bus, package, self.install_limits, &mut step)
            .map_err(bus_error)
    }

    /// What becomes of the loaded package file: installed, it is removed from the Store's
    /// own folder (a file on a stick or in a folder of the person is not the Store's);
    /// without room on the device it stays and is kept out of what the Store offers to
    /// free, because the installation that waits needs it. After any other failure it
    /// stays for the next try, until the start of the Store finds it left behind.
    fn settle_package(&self, package: &Path, result: &Result<(), StoreError>) {
        let mut blocked = self.blocked_package();
        match result {
            Ok(()) => {
                *blocked = None;
                if let Some(dir) = &self.package_cache {
                    crate::pkgcache::remove_installed(dir, package);
                }
            }
            Err(StoreError::Backend(BackendError::NoSpace { .. })) => {
                *blocked = Some(package.to_path_buf());
            }
            Err(_) => {}
        }
    }

    pub(super) fn blocked_package(&self) -> std::sync::MutexGuard<'_, Option<PathBuf>> {
        self.blocked
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The start of the Store: removes loaded package files and unfinished downloads that
    /// were left in its own folder for more than a day. Answers the bytes that went. Runs
    /// on the worker, bounded in names and time ([`crate::pkgcache`]).
    pub fn sweep_package_cache(&self) -> u64 {
        self.package_cache
            .as_deref()
            .map_or(0, |dir| crate::pkgcache::sweep(dir, SystemTime::now()))
    }
}
