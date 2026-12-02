//! A runtime component's download that breaks off, continues, starts over or is cancelled
//! (the archive is hundreds of megabytes: nothing is fetched twice without need, and
//! nothing that is not the signed archive is ever kept as it).

mod component_world;

use component_world::*;
use std::cell::RefCell;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use ultar_store::action::StoreEvent;
use ultar_store::component::fetch::{FileSource, FolderSource};
use ultar_store::component::ComponentError;
use ultar_store::error::{SourceError, StoreError};
use ultar_store::online::FetchError;

/// A source whose connection breaks after `limit` bytes of a read (as often as `breaks`
/// says) and that may or may not be able to continue a file.
struct Flaky<'a> {
    folder: FolderSource<'a>,
    limit: u64,
    breaks: RefCell<u32>,
    ranges: bool,
    reads: RefCell<Vec<(String, u64)>>,
}

impl FileSource for Flaky<'_> {
    fn read_file(
        &self,
        name: &str,
        from: u64,
        max: u64,
        sink: &mut dyn Write,
    ) -> Result<u64, FetchError> {
        self.reads.borrow_mut().push((name.to_owned(), from));
        if from > 0 && !self.ranges {
            return Err(FetchError::Status(200));
        }
        let breaking = name == ARCHIVE && *self.breaks.borrow() > 0;
        if !breaking {
            return self.folder.read_file(name, from, max, sink);
        }
        *self.breaks.borrow_mut() -= 1;
        let bytes = std::fs::read(self.folder.0.join(name)).unwrap();
        let (a, b) = (from as usize, (from + self.limit) as usize);
        sink.write_all(&bytes[a..b]).unwrap();
        Err(FetchError::Unreachable)
    }
}

#[test]
fn a_download_that_broke_off_continues_where_it_stopped() {
    let w = world();
    let source = Flaky {
        folder: FolderSource(&w.server),
        limit: 100_000,
        breaks: RefCell::new(1),
        ranges: true,
        reads: RefCell::new(Vec::new()),
    };
    let service = Service::with(&DONE);
    let first = install(&w, &source, &service);
    assert_eq!(result(&first), component(ComponentError::Download));
    assert!(service.asked.borrow().is_empty());
    // the checked small file and the part stay for the next try
    assert_eq!(in_downloads(&w), [format!("{ARCHIVE}.part"), UAP.into()]);
    let second = install(&w, &source, &service);
    assert_eq!(result(&second), Ok(()));
    let reads = source.reads.borrow();
    // the small file was not fetched again; the archive continued at byte 100000
    assert_eq!(
        *reads,
        [
            (UAP.to_string(), 0),
            (ARCHIVE.to_string(), 0),
            (ARCHIVE.to_string(), 100_000)
        ]
    );
}

#[test]
fn a_source_that_cannot_continue_is_read_again_from_the_start() {
    let w = world();
    let source = Flaky {
        folder: FolderSource(&w.server),
        limit: 100_000,
        breaks: RefCell::new(1),
        ranges: false,
        reads: RefCell::new(Vec::new()),
    };
    let service = Service::with(&DONE);
    assert_eq!(
        result(&install(&w, &source, &service)),
        component(ComponentError::Download)
    );
    assert_eq!(result(&install(&w, &source, &service)), Ok(()));
    let froms: Vec<u64> = source.reads.borrow().iter().map(|r| r.1).collect();
    assert_eq!(froms, [0, 0, 100_000, 0]);
}

#[test]
fn a_part_that_does_not_belong_to_the_signed_archive_is_thrown_away() {
    let w = world();
    std::fs::create_dir_all(&w.downloads).unwrap();
    std::fs::write(w.downloads.join(format!("{ARCHIVE}.part")), [9u8; 500]).unwrap();
    let service = Service::with(&DONE);
    let events = install(&w, &FolderSource(&w.server), &service);
    assert_eq!(
        result(&events),
        Err(StoreError::Source(SourceError::PackageMismatch))
    );
    assert!(service.asked.borrow().is_empty() && in_downloads(&w).is_empty());
    // the next try starts clean and works
    assert_eq!(
        result(&install(&w, &FolderSource(&w.server), &service)),
        Ok(())
    );
}

#[test]
fn cancelling_stops_the_download_silently_and_keeps_the_part() {
    /// Sets the stop flag while the archive is read.
    struct Cancelling<'a>(FolderSource<'a>, &'a AtomicBool);
    impl FileSource for Cancelling<'_> {
        fn read_file(
            &self,
            name: &str,
            from: u64,
            max: u64,
            sink: &mut dyn Write,
        ) -> Result<u64, FetchError> {
            if name == ARCHIVE {
                let bytes = std::fs::read(self.0 .0.join(name)).unwrap();
                sink.write_all(&bytes[..50_000]).unwrap();
                self.1.store(true, Ordering::Relaxed);
            }
            self.0.read_file(name, from, max, sink)
        }
    }
    let w = world();
    let cancel = AtomicBool::new(false);
    let service = Service::with(&DONE);
    let events = install_with(
        &w,
        &Cancelling(FolderSource(&w.server), &cancel),
        &service,
        &cancel,
    );
    // no end is reported (the model already dropped the operation), the service never asked
    assert!(!events
        .iter()
        .any(|e| matches!(e, StoreEvent::OperationDone { .. })));
    assert!(service.asked.borrow().is_empty());
    assert_eq!(
        std::fs::metadata(w.downloads.join(format!("{ARCHIVE}.part")))
            .unwrap()
            .len(),
        50_000
    );
}
