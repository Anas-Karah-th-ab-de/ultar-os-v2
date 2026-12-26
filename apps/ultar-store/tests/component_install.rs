//! Installing a runtime component end to end without a server or a bus: real files in a
//! temporary Downloads area, a really signed small file (`ultar-pkg`), a scripted source
//! and a scripted service. A success is only reported when the service said so; a file that
//! is not exactly what was signed never reaches the service.

mod component_world;

use component_world::*;
use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use ultar_store::action::StoreEvent;
use ultar_store::component::fetch::{FileSource, FolderSource};
use ultar_store::component::install::{install_component, Foreign, JobStep, Run, Started};
use ultar_store::component::{ComponentError, OpPhase};
use ultar_store::error::{BackendError, SourceError, StoreError};
use ultar_store::online::FetchError;

#[test]
fn a_good_component_is_fetched_checked_handed_over_and_followed_to_the_end() {
    let w = world();
    let service = Service::with(&DONE);
    let events = install(&w, &FolderSource(&w.server), &service);
    assert_eq!(result(&events), Ok(()));
    // the service was asked for exactly the downloaded small file
    assert_eq!(*service.asked.borrow(), [UAP]);
    assert_eq!(
        phases(&events),
        [
            OpPhase::Check,
            OpPhase::Unpack,
            OpPhase::Confirm,
            OpPhase::Unpack
        ]
    );
    // the download and the service's work were reported with their percent
    let percents: Vec<f32> = events
        .iter()
        .filter_map(|e| match e {
            StoreEvent::Progress { percent, .. } => *percent,
            _ => None,
        })
        .collect();
    assert!(percents.contains(&1.0) && percents.contains(&0.95));
    assert!(percents.iter().all(|p| (0.0..=1.0).contains(p)));
    // the service has its own checked copy: nothing stays in Downloads
    assert!(in_downloads(&w).is_empty());
}

#[test]
fn the_files_are_complete_and_exact_when_the_service_is_asked() {
    /// Looks into Downloads at the moment of the hand-over.
    struct Looking<'a>(&'a World);
    impl Foreign for Looking<'_> {
        fn start(&self, package: &str) -> Result<Started, ComponentError> {
            let w = self.0;
            assert_eq!(in_downloads(w), [ARCHIVE.to_string(), package.to_string()]);
            assert_eq!(std::fs::read(w.downloads.join(ARCHIVE)).unwrap(), w.archive);
            // the service (its own user, the areas' group) can read both, whatever the
            // Store's umask (077 in its cell) gave the files
            use std::os::unix::fs::PermissionsExt;
            for name in [ARCHIVE, package] {
                let mode = std::fs::metadata(w.downloads.join(name))
                    .unwrap()
                    .permissions()
                    .mode();
                assert_eq!(mode & 0o777, 0o644, "{name}");
            }
            Ok(Started::Busy)
        }
        fn next(&self, _job: u64) -> Option<JobStep> {
            None
        }
    }
    let w = world();
    // a part left by an earlier try, written with the cell's umask 077
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::create_dir_all(&w.downloads).unwrap();
        let mut part = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(w.downloads.join(format!("{ARCHIVE}.part")))
            .unwrap();
        part.write_all(&w.archive[..1000]).unwrap();
    }
    let run = Run {
        source: &FolderSource(&w.server),
        foreign: &Looking(&w),
        downloads: &w.downloads,
        trusted: &w.trusted,
        cancel: &AtomicBool::new(false),
    };
    let mut events = Vec::new();
    install_component(&run, "foreign.windows-programs", &w.files, &mut |e| {
        events.push(e)
    });
    assert_eq!(result(&events), component(ComponentError::Busy));
    // busy: the person tries again later, the files stay
    assert_eq!(in_downloads(&w), [ARCHIVE, UAP]);
}

#[test]
fn an_archive_of_the_wrong_size_or_content_never_reaches_the_service() {
    let mismatch = Err(StoreError::Source(SourceError::PackageMismatch));
    // shorter than signed
    let w = world();
    std::fs::write(w.server.join(ARCHIVE), &w.archive[..1000]).unwrap();
    let service = Service::with(&DONE);
    assert_eq!(
        result(&install(&w, &FolderSource(&w.server), &service)),
        mismatch
    );
    assert!(service.asked.borrow().is_empty());
    assert!(in_downloads(&w).is_empty());
    // longer than signed: not a byte more than the signed size is taken
    let w = world();
    let mut long = w.archive.clone();
    long.extend_from_slice(&[7; 4096]);
    std::fs::write(w.server.join(ARCHIVE), &long).unwrap();
    let service = Service::with(&DONE);
    assert_eq!(
        result(&install(&w, &FolderSource(&w.server), &service)),
        mismatch
    );
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
    // the right size, one byte changed
    let w = world();
    let mut changed = w.archive.clone();
    changed[12_345] ^= 1;
    std::fs::write(w.server.join(ARCHIVE), &changed).unwrap();
    let service = Service::with(&DONE);
    assert_eq!(
        result(&install(&w, &FolderSource(&w.server), &service)),
        mismatch
    );
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
}

#[test]
fn a_small_file_other_than_the_catalogue_pins_is_refused() {
    let mut w = world();
    w.files.sha256 = "00".repeat(32);
    let service = Service::with(&DONE);
    let events = install(&w, &FolderSource(&w.server), &service);
    assert_eq!(
        result(&events),
        Err(StoreError::Source(SourceError::PackageMismatch))
    );
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
}

#[test]
fn a_component_signed_by_an_unknown_key_is_deleted_before_the_archive_is_fetched() {
    /// Counts what is read.
    struct Counting<'a>(FolderSource<'a>, RefCell<Vec<String>>);
    impl FileSource for Counting<'_> {
        fn read_file(
            &self,
            name: &str,
            from: u64,
            max: u64,
            sink: &mut dyn Write,
        ) -> Result<u64, FetchError> {
            self.1.borrow_mut().push(name.to_owned());
            self.0.read_file(name, from, max, sink)
        }
    }
    let mut w = world();
    // the same component signed by somebody the device does not know; the catalogue (which
    // an attacker with the catalogue key would control) pins this very file
    let (stranger, _) = ultar_pkg::keygen();
    let archive = w.archive.clone();
    publish(
        &w.server,
        &stranger,
        &archive,
        (ARCHIVE, archive.len() as u64, &sha(&archive)),
    );
    let uap = std::fs::read(w.server.join(UAP)).unwrap();
    w.files.size_package = uap.len() as u64;
    w.files.sha256 = sha(&uap);
    let source = Counting(FolderSource(&w.server), RefCell::new(Vec::new()));
    let service = Service::with(&DONE);
    let events = install(&w, &source, &service);
    assert_eq!(result(&events), component(ComponentError::Signature));
    assert_eq!(*source.1.borrow(), [UAP]);
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
}

#[test]
fn the_signed_small_file_and_the_catalogue_must_pin_the_same_archive() {
    let mut w = world();
    // the catalogue names another digest than the small file signed
    let mut other = w.archive.clone();
    other[0] ^= 1;
    std::fs::write(w.server.join(ARCHIVE), &other).unwrap();
    w.files.sha256_archive = sha(&other);
    let service = Service::with(&DONE);
    let events = install(&w, &FolderSource(&w.server), &service);
    assert_eq!(
        result(&events),
        Err(StoreError::Source(SourceError::PackageMismatch))
    );
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
}

#[test]
fn every_end_of_the_service_is_told_as_it_is() {
    use ComponentError as E;
    let lost = Err(StoreError::Backend(BackendError::Unreachable));
    // (the service's steps, the end, whether the files stay for another try)
    let cases: [(&[JobStep], Result<(), StoreError>, bool); 8] = [
        (
            &[JobStep::Asking, JobStep::Declined],
            component(E::Declined),
            true,
        ),
        (
            &[JobStep::Failed(E::NoConfirmation)],
            component(E::NoConfirmation),
            true,
        ),
        (&[JobStep::Failed(E::Kept)], component(E::Kept), false),
        (
            &[
                JobStep::Asking,
                JobStep::Working(30),
                JobStep::Failed(E::Damaged),
            ],
            component(E::Damaged),
            false,
        ),
        (&[JobStep::Failed(E::NoSpace)], component(E::NoSpace), false),
        (
            &[JobStep::Failed(E::NotAccepted)],
            component(E::NotAccepted),
            false,
        ),
        (&[JobStep::Failed(E::Failed)], component(E::Failed), false),
        // the bus ended before the job did: nothing is claimed
        (&[JobStep::Asking], lost, false),
    ];
    for (steps, end, kept) in cases {
        let w = world();
        let service = Service::with(steps);
        let events = install(&w, &FolderSource(&w.server), &service);
        assert_eq!(result(&events), end, "{steps:?}");
        assert_eq!(*service.asked.borrow(), [UAP]);
        assert_eq!(!in_downloads(&w).is_empty(), kept, "{steps:?}");
    }
    // the request itself: busy, refused, service gone
    for (start, end) in [
        (Ok(Started::Busy), component(E::Busy)),
        (Ok(Started::Refused), component(E::Failed)),
        (Err(E::NoService), component(E::NoService)),
    ] {
        let w = world();
        let service = Service::answering(start);
        let events = install(&w, &FolderSource(&w.server), &service);
        assert_eq!(result(&events), end);
        assert_eq!(phases(&events), [OpPhase::Check]);
    }
}

#[test]
fn a_device_that_could_not_write_keeps_the_good_download() {
    let w = world();
    let service = Service::with(&[
        JobStep::Working(35),
        JobStep::Failed(ComponentError::NotWritten),
    ]);
    let events = install(&w, &FolderSource(&w.server), &service);
    assert_eq!(result(&events), component(ComponentError::NotWritten));
    assert_eq!(in_downloads(&w), [ARCHIVE, UAP]);
}

#[test]
fn files_that_are_already_there_and_exact_are_not_fetched_again() {
    /// Refuses every read.
    struct Nothing;
    impl FileSource for Nothing {
        fn read_file(&self, _: &str, _: u64, _: u64, _: &mut dyn Write) -> Result<u64, FetchError> {
            Err(FetchError::Unreachable)
        }
    }
    let w = world();
    // a declined try leaves the files
    let declined = Service::with(&[JobStep::Asking, JobStep::Declined]);
    install(&w, &FolderSource(&w.server), &declined);
    assert_eq!(in_downloads(&w), [ARCHIVE, UAP]);
    // the next try needs no source at all
    let service = Service::with(&DONE);
    assert_eq!(result(&install(&w, &Nothing, &service)), Ok(()));
    // a changed file in Downloads is not trusted: it is fetched again (here: cannot be)
    install(&w, &FolderSource(&w.server), &declined);
    std::fs::write(w.downloads.join(ARCHIVE), b"changed by somebody").unwrap();
    let service = Service::with(&DONE);
    assert_eq!(
        result(&install(&w, &Nothing, &service)),
        component(ComponentError::Download)
    );
    assert!(service.asked.borrow().is_empty());
}
