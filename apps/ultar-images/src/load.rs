//! Reading a picture file on a thread of its own: the window stays usable meanwhile, and the
//! reading is given up when nobody waits for it any more.

use crate::decode::{self, Film, Picture};
use crate::drawing::Painter;
use crate::place::{self, Place, ReadError};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A picture file read: its (first) picture, and the animation if it is one.
pub struct Read {
    /// The picture.
    pub picture: Picture,
    /// Its animation.
    pub film: Option<Film>,
}

/// Reads and decodes the picture at `place` (every name opened from its folder, no link
/// followed).
pub fn read(areas: &Path, place: &Place) -> Result<Read, ReadError> {
    let never = AtomicBool::new(false);
    read_with(areas, place, &Painter::default(), &never)
}

/// As [`read`]; `painter` paints a drawing, until `stop` is set.
fn read_with(
    areas: &Path,
    place: &Place,
    painter: &Painter,
    stop: &AtomicBool,
) -> Result<Read, ReadError> {
    let folder = place::open_folder(areas, &place.folder)?;
    let file = place::open_file(&folder, &place.name)?;
    read_open(file, painter, stop)
}

/// Reads and decodes the open `file`.
fn read_open(file: File, painter: &Painter, stop: &AtomicBool) -> Result<Read, ReadError> {
    let bytes = decode::read_file(file)?;
    let picture = decode::decode_with(&bytes, &|drawing| painter.paint(drawing, stop))?;
    let film = decode::film(&bytes);
    Ok(Read { picture, film })
}

/// What is read.
pub(crate) enum What {
    /// The picture at a place below the areas.
    Place(std::path::PathBuf, Place),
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
    /// Starts reading; `inline`: on the calling thread (tests).
    pub fn start(what: What, painter: Painter, inline: bool) -> Loading {
        let (tell, answer) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let given_up = stop.clone();
        let work = move || {
            let read = match what {
                What::Place(areas, place) => read_with(&areas, &place, &painter, &given_up),
                What::Open(file) => read_open(file, &painter, &given_up),
            };
            let _ = tell.send(read);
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
            Err(TryRecvError::Disconnected) => Some(Err(ReadError::Damaged)),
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
