//! The fixture of the component installation tests: a server folder with a really signed
//! component (`ultar-pkg`), the trusted keys, an empty Downloads area and a scripted
//! service.

#![allow(dead_code)]

use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use ultar_store::action::StoreEvent;
use ultar_store::component::fetch::FileSource;
use ultar_store::component::install::{install_component, Foreign, JobStep, Run, Started};
use ultar_store::component::{ComponentError, ComponentFiles, OpPhase};
use ultar_store::error::{BackendError, StoreError};

pub const UAP: &str = "foreign.linux-runtime-26.04-1-windows-amd64.uap";
pub const ARCHIVE: &str = "foreign.linux-runtime-26.04-1-windows-amd64.tar.gz";

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// A server folder with a signed component, the trusted keys and an empty Downloads area.
pub struct World {
    pub _tmp: tempfile::TempDir,
    pub server: PathBuf,
    pub downloads: PathBuf,
    pub trusted: PathBuf,
    pub files: ComponentFiles,
    pub archive: Vec<u8>,
}

/// Signs a small file for `archive` with `key` and writes both into `dir`.
pub fn publish(dir: &Path, key: &str, archive: &[u8], pinned: (&str, u64, &str)) {
    let work = dir.join("pkg");
    std::fs::create_dir_all(work.join("payload")).unwrap();
    std::fs::write(work.join("payload/runtime.txt"), b"version=26.04-1\n").unwrap();
    std::fs::write(
        work.join("manifest.toml"),
        format!(
            "id = \"foreign.linux-runtime\"\nname = \"Linux area\"\nversion = \"26.04-1\"\n\
             arch = \"x86_64\"\nkind = \"data\"\npublisher = \"KM Code Craft\"\nsize = 1\n\n\
             [component]\narchive = \"{}\"\nsize = {}\nsha256 = \"{}\"\nunpacked = 9\n\
             components = \"windows\"\n",
            pinned.0, pinned.1, pinned.2
        ),
    )
    .unwrap();
    ultar_pkg::pack_and_sign(
        &work.join("manifest.toml"),
        &work.join("payload"),
        &dir.join(UAP),
        key,
    )
    .unwrap();
    std::fs::write(dir.join(ARCHIVE), archive).unwrap();
    std::fs::remove_dir_all(work).unwrap();
}

pub fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let (server, downloads, trusted) = (
        tmp.path().join("server"),
        tmp.path().join("areas/downloads"),
        tmp.path().join("trusted"),
    );
    for dir in [&server, &trusted] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let (private, public) = ultar_pkg::keygen();
    std::fs::write(trusted.join("km-code-craft.ed25519"), public).unwrap();
    let archive: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    publish(
        &server,
        &private,
        &archive,
        (ARCHIVE, archive.len() as u64, &sha(&archive)),
    );
    let uap = std::fs::read(server.join(UAP)).unwrap();
    let files = ComponentFiles {
        dir: server.display().to_string(),
        package: UAP.into(),
        size_package: uap.len() as u64,
        sha256: sha(&uap),
        archive: ARCHIVE.into(),
        size_archive: archive.len() as u64,
        sha256_archive: sha(&archive),
    };
    World {
        _tmp: tmp,
        server,
        downloads,
        trusted,
        files,
        archive,
    }
}

/// The service, answering from a script and recording what it was asked.
pub struct Service {
    pub start: Result<Started, ComponentError>,
    pub steps: RefCell<Vec<JobStep>>,
    pub asked: RefCell<Vec<String>>,
}

impl Service {
    pub fn with(steps: &[JobStep]) -> Self {
        Self {
            start: Ok(Started::Job(7)),
            steps: RefCell::new(steps.iter().rev().copied().collect()),
            asked: RefCell::new(Vec::new()),
        }
    }

    pub fn answering(start: Result<Started, ComponentError>) -> Self {
        Self {
            start,
            ..Self::with(&[])
        }
    }
}

impl Foreign for Service {
    fn start(&self, package: &str) -> Result<Started, ComponentError> {
        self.asked.borrow_mut().push(package.to_owned());
        self.start
    }

    fn next(&self, job: u64) -> Option<JobStep> {
        assert_eq!(job, 7);
        self.steps.borrow_mut().pop()
    }
}

/// Runs one installation; returns every event.
pub fn install(w: &World, source: &dyn FileSource, service: &Service) -> Vec<StoreEvent> {
    install_with(w, source, service, &AtomicBool::new(false))
}

pub fn install_with(
    w: &World,
    source: &dyn FileSource,
    service: &Service,
    cancel: &AtomicBool,
) -> Vec<StoreEvent> {
    let run = Run {
        source,
        foreign: service,
        downloads: &w.downloads,
        trusted: &w.trusted,
        cancel,
    };
    let mut events = Vec::new();
    install_component(&run, "foreign.windows-programs", &w.files, &mut |e| {
        events.push(e)
    });
    events
}

pub fn result(events: &[StoreEvent]) -> Result<(), StoreError> {
    match events.last() {
        Some(StoreEvent::OperationDone { app, result }) => {
            assert_eq!(app, "foreign.windows-programs");
            result.clone()
        }
        other => panic!("no end: {other:?}"),
    }
}

pub fn component(e: ComponentError) -> Result<(), StoreError> {
    Err(StoreError::Backend(BackendError::Component(e)))
}

pub fn phases(events: &[StoreEvent]) -> Vec<OpPhase> {
    events
        .iter()
        .filter_map(|e| match e {
            StoreEvent::Phase { phase, .. } => Some(*phase),
            _ => None,
        })
        .collect()
}

pub fn in_downloads(w: &World) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&w.downloads)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

pub const DONE: [JobStep; 5] = [
    JobStep::Working(2),
    JobStep::Asking,
    JobStep::Working(20),
    JobStep::Working(95),
    JobStep::Done,
];
