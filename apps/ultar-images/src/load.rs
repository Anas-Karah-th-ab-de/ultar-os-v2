//! Reading a picture file on a thread of its own: the window stays usable meanwhile, and the
//! reading is given up when nobody waits for it any more.

use crate::place::{self, Place, ReadError};
use crate::reader::{Read, Reader};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Opens the picture at `place` below `areas`: every name from its folder, no link followed.
fn open(areas: &Path, place: &Place) -> Result<File, ReadError> {
    let folder = place::open_folder(areas, &place.folder)?;
    Ok(place::open_file(&folder, &place.name)?)
}

/// What is read.
pub(crate) enum What {
    /// The picture at a place below the areas.
    Place(PathBuf, Place),
    /// A file the person chose.
    Open(File),
}

/// A reading takes longer than this: the window offers to stop it.
const LONG: Duration = Duration::from_secs(1);

/// A reading under way. Dropping it gives it up.
pub(crate) struct Loading {
    answer: Receiver<Result<Read, ReadError>>,
    stop: Arc<AtomicBool>,
    began: Instant,
    /// The window offers to stop it.
    pub offered: bool,
}

impl Loading {
    /// `reader` reads `what`; `inline`: on the calling thread (tests).
    pub fn start(what: What, reader: Reader, inline: bool) -> Loading {
        let (tell, answer) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let given_up = stop.clone();
        let work = move || {
            let file = match what {
                What::Place(areas, place) => open(&areas, &place),
                What::Open(file) => Ok(file),
            };
            let _ = tell.send(file.and_then(|file| reader.read(file, &given_up)));
        };
        if inline {
            work();
        } else {
            std::thread::spawn(work);
        }
        Loading {
            answer,
            stop,
            began: Instant::now(),
            offered: false,
        }
    }

    /// What was read, once it is there.
    pub fn take(&self) -> Option<Result<Read, ReadError>> {
        match self.answer.try_recv() {
            Ok(read) => Some(read),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(ReadError::BrokeOff)),
        }
    }

    /// It takes so long that the person may want to stop it, and the window does not say so yet.
    pub fn long(&self) -> bool {
        !self.offered && self.began.elapsed() >= LONG
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
