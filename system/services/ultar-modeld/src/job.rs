//! One installation at a time, on its own thread: copy (or fetch) and check the parts, then
//! assemble and check the whole files. The service reads the progress on every tick.

use std::sync::{Arc, Mutex};
use ultar_bus::messages::model::{Failure, Phase};
use ultar_modelpack::net::Server;
use ultar_modelpack::source::{FolderSource, Found};
use ultar_modelpack::store::Store;
use ultar_modelpack::Error;

/// Where a job stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    /// What it does.
    pub phase: Phase,
    /// Bytes done.
    pub done: u64,
    /// Bytes in all.
    pub total: u64,
    /// Why it failed.
    pub failure: Failure,
}

impl Progress {
    /// A job runs (it neither finished nor failed, and is past the question).
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Copying | Phase::Assembling)
    }
}

/// The progress shared between the job's thread and the service.
pub type Shared = Arc<Mutex<Progress>>;

/// The failure for an error of the pack library.
pub fn failure_of(e: &Error) -> Failure {
    match e {
        Error::HashMismatch(_) | Error::SizeMismatch(_) => Failure::Checksum,
        Error::Missing(_) => Failure::Missing,
        Error::NoSpace { .. } => Failure::Space,
        Error::BadManifest(_) | Error::BadSignature | Error::UnknownSigner => Failure::Checksum,
        Error::Io(_) => Failure::Io,
    }
}

fn set(shared: &Shared, f: impl FnOnce(&mut Progress)) {
    if let Ok(mut p) = shared.lock() {
        f(&mut p);
    }
}

/// Installs `pack` into `store` (blocking); the progress goes to `shared`.
pub fn install(pack: &Found, store: &Store, shared: &Shared) -> Result<(), Error> {
    let m = &pack.manifest;
    let total = m.total_size();
    set(shared, |p| {
        *p = Progress {
            phase: Phase::Copying,
            done: total - store.remaining(m).min(total),
            total,
            failure: Failure::None,
        }
    });
    let mut progress = |done, all| {
        set(shared, |p| {
            p.done = done;
            p.total = all;
        })
    };
    match &pack.server {
        None => store.fetch(m, &FolderSource(pack.dir.clone()), &mut progress)?,
        Some(url) => {
            let server = Server::new(url).ok_or(Error::Missing(url.clone()))?;
            server.fetch(m, store, &mut progress)?;
        }
    }
    set(shared, |p| p.phase = Phase::Assembling);
    store.assemble(m)
}

/// Runs [`install`] on its own thread; at the end the progress says done or why it failed.
pub fn start(pack: Found, store: Store, shared: Shared) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("install".into())
        .spawn(move || {
            let result = install(&pack, &store, &shared);
            set(&shared, |p| match result {
                Ok(()) => {
                    p.phase = Phase::Done;
                    p.done = p.total;
                }
                Err(e) => {
                    eprintln!(
                        "ultar-modeld: {} {}: {e}",
                        pack.manifest.id, pack.manifest.version
                    );
                    p.phase = Phase::Failed;
                    p.failure = failure_of(&e);
                }
            });
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_what_the_person_is_told() {
        assert_eq!(
            failure_of(&Error::HashMismatch("p".into())),
            Failure::Checksum
        );
        assert_eq!(failure_of(&Error::Missing("p".into())), Failure::Missing);
        assert_eq!(
            failure_of(&Error::NoSpace { need: 2, free: 1 }),
            Failure::Space
        );
        assert_eq!(failure_of(&Error::Io("x".into())), Failure::Io);
    }

    #[test]
    fn only_copying_and_assembling_count_as_running() {
        let mut p = Progress::default();
        assert!(!p.running());
        p.phase = Phase::Copying;
        assert!(p.running());
        p.phase = Phase::Failed;
        assert!(!p.running());
    }
}
