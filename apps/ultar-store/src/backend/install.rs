//! Installing one app package: the source's download, then the launcher's part, and what
//! happens to the loaded package file afterwards.

use super::{bus_error, SystemBackend};
use crate::action::StoreEvent;
use crate::component::OpPhase;
use crate::error::{BackendError, SourceError, StoreError};
use crate::source::PackageWatch;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use ultar_bus::messages::launcher::{self, PermissionState};

impl SystemBackend {
    /// Installs one package. The online source downloads it first and checks it against the
    /// digest its signed catalogue pins; the loaded share is reported while it comes. The
    /// launcher then verifies the package signature (ultar-pkg): a refused package answers
    /// ERROR_PACKAGE_REFUSED and nothing is written; a device without room for it answers
    /// ERROR_NO_SPACE. Each part names itself before its percent ([`StoreEvent::Phase`]:
    /// the download when it really loads, then the launcher's check and unpacking), which
    /// also takes the number of the part before back. After a cancel – during the download or
    /// the launcher's part – nothing is installed and nothing is reported (the model already
    /// took the operation away); one that came too late reports the installed app.
    ///
    /// The launcher's answer names the permissions the package declares. A package installed
    /// from the catalogue may declare none its signed entry does not show (the person agreed
    /// to the entry's list, OFFEN-PLAN 2.12): one that declares more is refused and removed
    /// again at once ([`excess_permissions`], [`BackendError::PermissionsExceedCatalog`]).
    pub(super) fn run_install(
        &self,
        app: String,
        path: String,
        catalog_permissions: Option<Vec<String>>,
        needs: Option<u64>,
        send: &mut dyn FnMut(StoreEvent),
    ) {
        use std::sync::atomic::Ordering;
        // asked before anything is loaded: a device without room for the app is told at once,
        // not after the download (OFFEN-PLAN 2.14)
        if let Some(short) = self.room_before_download(needs) {
            send(StoreEvent::OperationDone {
                app,
                result: Err(StoreError::Backend(short)),
            });
            return;
        }
        let (fetched, disk_full) = self.fetch_package(&app, Path::new(&path), send);
        if self.cancel.load(Ordering::Relaxed) {
            return;
        }
        let result = match fetched {
            Ok(()) => {
                send(StoreEvent::Phase {
                    app: app.clone(),
                    phase: OpPhase::Unpack,
                });
                self.install_package(&app, &path, catalog_permissions.as_deref(), send)
                    .map_err(StoreError::Backend)
            }
            Err(_) if disk_full => Err(StoreError::Backend(BackendError::DiskFull)),
            Err(e) => Err(StoreError::Source(e)),
        };
        self.settle_package(Path::new(&path), &result);
        // cancelled in the launcher's part: nothing was installed, nothing to report
        let declined = matches!(result, Err(StoreError::Backend(BackendError::Declined)));
        if declined && self.cancel.load(Ordering::Relaxed) {
            return;
        }
        send(StoreEvent::OperationDone { app, result });
    }

    /// The source's part of an installation: loads the package when it is not there yet and
    /// reports the loaded share; also answers whether the disk ran full meanwhile.
    fn fetch_package(
        &self,
        app: &str,
        path: &Path,
        send: &mut dyn FnMut(StoreEvent),
    ) -> (Result<(), SourceError>, bool) {
        let mut loading = false;
        let mut progress = |share: f32| {
            if !std::mem::replace(&mut loading, true) {
                send(StoreEvent::Phase {
                    app: app.to_owned(),
                    phase: OpPhase::Download,
                });
            }
            send(StoreEvent::Progress {
                app: app.to_owned(),
                percent: Some(share),
            });
        };
        let mut watch = PackageWatch {
            cancel: Some(&self.cancel),
            progress: Some(&mut progress),
            disk_full: false,
        };
        let fetched = self.source_now().ensure_package(path, &mut watch);
        (fetched, watch.disk_full)
    }

    /// The launcher's part of an installation, with its share of the work as the percent,
    /// and the comparison of the declared permissions with the catalogue entry's.
    fn install_package(
        &self,
        app: &str,
        package: &str,
        catalog_permissions: Option<&[String]>,
        send: &mut dyn FnMut(StoreEvent),
    ) -> Result<(), BackendError> {
        let bus = self.bus.as_ref().ok_or(BackendError::NoLauncher)?;
        let mut step = |share: f32| {
            send(StoreEvent::Progress {
                app: app.to_owned(),
                percent: Some(share),
            });
        };
        let reply = crate::space::install_followed(
            bus,
            package,
            self.install_limits,
            &self.cancel,
            &mut step,
        )
        .map_err(bus_error)?;
        let Some(allowed) = catalog_permissions else {
            return Ok(());
        };
        let extra = excess_permissions(&reply.declared, allowed);
        if extra.is_empty() {
            return Ok(());
        }
        // registered already: take it away again before anything starts it (its data stays,
        // an update's data too); a base app the launcher keeps stays and the error says so
        let removed = self
            .call(&launcher::Uninstall {
                app: reply.app,
                keep_data: true,
            })
            .is_ok();
        Err(BackendError::PermissionsExceedCatalog { extra, removed })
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

    /// The launcher's free bytes where apps are kept, compared with what the app needs
    /// installed plus the launcher's reserve ([`crate::space::required`]): `Some(NoSpace)`
    /// when they do not suffice. Without a figure from the catalogue, without a launcher or
    /// without an answer nothing is decided here – the launcher's own check stays.
    fn room_before_download(&self, needs: Option<u64>) -> Option<BackendError> {
        needs?;
        let reply = self.call(&launcher::FreeItems {}).ok()?;
        let available = reply.available?;
        let required = crate::space::required(needs, reply.reserve)?;
        (available < required).then_some(BackendError::NoSpace {
            required: Some(required),
            available: Some(available),
        })
    }

    /// The installation that waited for room was cancelled: the package it waited with is
    /// removed when it lies in the Store's own folder (a file on a stick or in a folder of the
    /// person stays).
    pub(super) fn drop_blocked_package(&self) {
        let waiting = self.blocked_package().take();
        if let (Some(dir), Some(package)) = (&self.package_cache, waiting) {
            crate::pkgcache::remove_installed(dir, &package);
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

/// The permissions the package declares that the catalogue entry does not show, in the
/// launcher's order. Granted or not makes no difference: the person agreed to the entry's
/// list only, and a declared permission can be granted later.
pub fn excess_permissions(declared: &[PermissionState], catalog: &[String]) -> Vec<String> {
    declared
        .iter()
        .filter(|p| !catalog.contains(&p.name))
        .map(|p| p.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(name: &str, granted: bool) -> PermissionState {
        PermissionState {
            name: name.into(),
            granted,
        }
    }

    #[test]
    fn only_what_the_catalogue_entry_shows_may_be_declared() {
        let catalog = vec!["files".to_string(), "network".to_string()];
        assert!(excess_permissions(&[], &catalog).is_empty());
        assert!(excess_permissions(&[state("network", true)], &catalog).is_empty());
        assert_eq!(
            excess_permissions(
                &[
                    state("network", false),
                    state("background", false),
                    state("ui.capture", true)
                ],
                &catalog
            ),
            ["background", "ui.capture"]
        );
        // an entry without permissions allows none
        assert_eq!(
            excess_permissions(&[state("network", false)], &[]),
            ["network"]
        );
    }
}
