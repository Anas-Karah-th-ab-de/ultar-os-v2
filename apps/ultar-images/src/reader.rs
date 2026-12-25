//! Picture files are read in a process apart (`ultar-apart`). They come from anywhere, and none
//! may take the window with it: a decoder can break off, a small file can ask for all the memory
//! there is, a few lines of SVG for minutes of work. So the program starts itself once more as a
//! helper without rights, which reads one file – a photo, an animation or a drawing – and writes
//! its pixels into memory both share; the window shows them from there. The helper for the next
//! file is ready before the person goes on to it. One that works is ended at once when nobody
//! waits any more, and after [`Reader::MOST`] in any case.

use crate::decode::{self, Film, Picture, MAX_FILE, MAX_FILM, MAX_FRAMES, MAX_PIXELS};
use crate::place::ReadError;
use std::fs::File;
use std::io::{self, Read as _, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_apart::{Limits, Lost, Readers, Room, Rooms};

/// The argument by which the program knows that it is the helper.
pub const FLAG: &str = "--read-picture";
/// The file, and the pixels of the largest picture or animation.
const ROOMS: Rooms = Rooms {
    question: MAX_FILE,
    answer: if MAX_PIXELS * 4 > MAX_FILM {
        MAX_PIXELS * 4
    } else {
        MAX_FILM
    },
};
/// Address space of the helper: the file, a large picture of 16 bits a colour while it is turned,
/// its stacks and the program itself.
const SPACE: u64 = 3 << 29;
/// Longest word about the pixels: whether it went well, how often an animation plays, and of each
/// of its pictures the size and the time.
const MOST_HEAD: usize = 1 + 4 + MAX_FRAMES * 12;
/// Bytes of a file taken over at once.
const PART: usize = 256 << 10;
/// The reasons an answer may give, by their number less one.
const REASONS: [ReadError; 3] = [
    ReadError::Unsupported,
    ReadError::TooLarge,
    ReadError::Damaged,
];

/// A picture file read: its (first) picture, and the animation if it is one.
#[derive(Debug, PartialEq, Eq)]
pub struct Read {
    /// The picture.
    pub picture: Picture,
    /// Its animation.
    pub film: Option<Film>,
}

impl Read {
    /// Reads the file `bytes` here.
    fn here(bytes: &[u8]) -> Result<Read, ReadError> {
        match decode::film(bytes) {
            Some(film) => Ok(Read::film(film)),
            None => decode::decode(bytes).map(Read::still),
        }
    }

    fn still(picture: Picture) -> Read {
        Read {
            picture,
            film: None,
        }
    }

    fn film(film: Film) -> Read {
        Read {
            picture: Picture::clone(&film.frames[0].0),
            film: Some(film),
        }
    }
}

/// The helper: what the program does when it was started with [`FLAG`].
pub fn serve() -> ExitCode {
    let limits = Limits {
        question: 0,
        space: SPACE,
        // (the window ends it long before; this is for one that looks at the time no more)
        time: Reader::MOST * 3,
    };
    ultar_apart::serve_once(&limits, |file, out| match write(file, out) {
        Ok(head) => {
            let words = head.into_iter().flat_map(u32::to_le_bytes);
            std::iter::once(0).chain(words).collect()
        }
        Err(e) => {
            let reason = REASONS.iter().position(|r| *r == e);
            vec![reason.map_or(REASONS.len(), |i| i + 1) as u8]
        }
    })
}

/// Writes the pixels of the picture `file` to `out`. What it says about them: how often they play
/// (0: on and on), then the width, the height and the milliseconds of each picture.
fn write(file: &[u8], out: &mut impl Write) -> Result<Vec<u32>, ReadError> {
    let Some(film) = decode::film(file) else {
        let (width, height) = decode::write_rgba(file, out)?;
        return Ok(vec![0, width, height, 0]);
    };
    let mut head = vec![film.times.unwrap_or(0)];
    for (picture, shown) in film.frames {
        let written = out.write_all(&picture.rgba());
        written.map_err(|_| ReadError::TooLarge)?;
        let shown = u32::try_from(shown.as_millis()).unwrap_or(u32::MAX);
        head.extend([picture.width, picture.height, shown]);
    }
    Ok(head)
}

/// What a helper said and wrote, as the pictures it stands for; nonsense is a damaged file.
fn take(said: &[u8], room: Room) -> Result<Read, ReadError> {
    let Some((0, head)) = said.split_first() else {
        let reason = said.first().and_then(|n| usize::from(*n).checked_sub(1));
        let reason = reason.and_then(|i| REASONS.get(i)).copied();
        return Err(reason.unwrap_or(ReadError::Damaged));
    };
    let words = head.chunks_exact(4);
    let words = words.map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let words: Vec<u32> = words.collect();
    let (times, each) = words.split_first().ok_or(ReadError::Damaged)?;
    let each = each.chunks_exact(3);
    let sizes: Vec<(u32, u32)> = each.clone().map(|e| (e[0], e[1])).collect();
    let mut pictures = Picture::kept(&sizes, room).ok_or(ReadError::Damaged)?;
    match pictures.len() {
        0 => Err(ReadError::Damaged),
        1 => Ok(Read::still(pictures.remove(0))),
        _ => {
            let shown = each.map(|e| Duration::from_millis(e[2].into()));
            Ok(Read::film(Film {
                frames: pictures.into_iter().map(Arc::new).zip(shown).collect(),
                times: Some(*times).filter(|n| *n > 0),
            }))
        }
    }
}

/// Who reads the picture files of a window.
#[derive(Clone, Debug)]
pub struct Reader {
    helpers: Option<Readers>,
    most: Duration,
}

impl Default for Reader {
    /// The thread that asks: nothing keeps it from what a file does to it (tests).
    fn default() -> Reader {
        Reader {
            helpers: None,
            most: Reader::MOST,
        }
    }
}

impl Reader {
    /// Longest work on one picture.
    pub const MOST: Duration = Duration::from_secs(20);

    /// Helper processes of `program`, which calls [`serve`] when it is started with [`FLAG`].
    pub fn apart(program: PathBuf) -> Reader {
        Reader {
            helpers: Some(Readers::new(program, FLAG, ROOMS)),
            ..Reader::default()
        }
    }

    /// The same reader with another longest time (tests).
    pub fn at_most(mut self, most: Duration) -> Reader {
        self.most = most;
        self
    }

    /// Reads the picture `file` until `stop` is set.
    pub(crate) fn read(&self, file: File, stop: &AtomicBool) -> Result<Read, ReadError> {
        let ready = self.helpers.as_ref().map(Readers::next);
        let Some(Ok(mut helper)) = ready else {
            // (a system that starts no second process shows pictures all the same)
            if ready.is_some() {
                eprintln!("ultar-images: no process apart, the picture is read in the window's");
            }
            return Read::here(&decode::read_file(file)?);
        };
        let stop = || stop.load(Ordering::Relaxed);
        fill(&mut helper, file, &stop)?;
        match helper.ask(MOST_HEAD, self.most, &stop) {
            Ok((said, room)) => take(&said, room),
            Err(Lost::Slow) => Err(ReadError::Endless),
            Err(Lost::Stopped) => Err(ReadError::Stopped),
            Err(Lost::Start | Lost::Broken) => Err(ReadError::BrokeOff),
        }
    }
}

/// Hands the whole `file` over.
fn fill(to: &mut impl Write, mut file: File, stop: &dyn Fn() -> bool) -> Result<(), ReadError> {
    let mut part = vec![0; PART];
    loop {
        if stop() {
            return Err(ReadError::Stopped);
        }
        let n = match file.read(&mut part) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(ReadError::Damaged),
        };
        // (its room is as large as the largest file taken)
        to.write_all(&part[..n]).map_err(|_| ReadError::TooLarge)?;
    }
}
