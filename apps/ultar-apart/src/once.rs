//! One file, one helper. What is large does not go over the socket: the app writes the file into
//! memory it shares with the helper, the helper what it made of it into another piece, and
//! neither can change any more when the other side looks at it ([`Room`], [`Kept`]). The helper is
//! gone when its answer is there, so nothing of a hostile file waits for the next one – and the
//! next helper is started before it is needed, so nobody waits for that either.

use crate::{Helper, Kept, Limits, Lost, Room};
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Most bytes of the file and of what is made of it.
#[derive(Clone, Copy, Debug)]
pub struct Rooms {
    /// The file.
    pub question: u64,
    /// The large part of the answer.
    pub answer: u64,
}

/// Where the helpers for the files of a window come from: one is always ready. It ends with the
/// last clone of this.
#[derive(Clone, Debug)]
pub struct Readers(Arc<Mutex<Receiver<Result<Reader, Lost>>>>);

impl Readers {
    /// Helpers of `program`, which calls [`serve_once`] when it is started with `flag`.
    pub fn new(program: PathBuf, flag: &'static str, rooms: Rooms) -> Readers {
        // Nothing waits in between: the thread holds the helper that is ready, and starts the next
        // one when it was taken. (A helper ends with the thread that started it, so that thread
        // has to stay.)
        let (ready, next) = sync_channel(0);
        let start = move || while ready.send(Reader::start(&program, flag, rooms)).is_ok() {};
        let thread = std::thread::Builder::new().name("apart-ready".into());
        // (without it every file gets `Lost::Start`)
        let _ = thread.spawn(start);
        Readers(Arc::new(Mutex::new(next)))
    }

    /// The helper for the next file.
    pub fn next(&self) -> Result<Reader, Lost> {
        let next = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        next.recv().unwrap_or(Err(Lost::Start))
    }
}

/// A helper that reads one file. The file is what is written here ([`Write`]); one that is larger
/// than its room ends in an error.
#[derive(Debug)]
pub struct Reader {
    helper: Helper,
    question: Room,
    answer: Room,
    long: u64,
}

impl Write for Reader {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.question.file().write(bytes)?;
        self.long += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Reader {
    fn start(program: &Path, flag: &str, rooms: Rooms) -> Result<Reader, Lost> {
        let room = |most| Room::new(most).map_err(|_| Lost::Start);
        let (question, answer) = (room(rooms.question)?, room(rooms.answer)?);
        let helper = Helper::sharing(program, flag, Some(&question), Some(&answer))?;
        Ok(Reader {
            helper,
            question,
            answer,
            long: 0,
        })
    }

    /// Hands the file over and waits as [`Helper::ask`] does. Gives back what the helper says about
    /// its answer and the memory it wrote that into. The helper is gone in any case.
    pub fn ask(
        mut self,
        most: usize,
        time: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<(Vec<u8>, Room), Lost> {
        let said = self.helper.ask(&self.long.to_le_bytes(), most, time, stop)?;
        Ok((said, self.answer))
    }

    /// The helper's process id (tests look whether it is gone).
    pub fn id(&self) -> u32 {
        self.helper.id()
    }
}

/// The helper of a [`Reader`], as [`crate::serve`]. `read` gets the file, writes what is large and
/// says what the app has to know about it; nothing (an empty answer) means that it could not.
pub fn serve_once(limits: &Limits, read: impl Fn(&[u8], &mut File) -> Vec<u8>) -> ExitCode {
    let own = |fd: std::os::fd::BorrowedFd| fd.try_clone_to_owned();
    let question = own(std::io::stderr().as_fd());
    let (Ok(question), Ok(answer)) = (question, own(std::io::stdout().as_fd())) else {
        return ExitCode::from(2);
    };
    let mut answer = File::from(answer);
    let limits = Limits {
        question: size_of::<u64>(),
        ..*limits
    };
    crate::serve(&limits, |long| {
        file(&question, long).map_or_else(Vec::new, |file| read(&file, &mut answer))
    })
}

/// The file the app wrote, as many bytes as it says.
fn file(question: &OwnedFd, long: &[u8]) -> Option<Kept> {
    let long = u64::from_le_bytes(long.try_into().ok()?);
    Kept::of(question.as_fd(), usize::try_from(long).ok()?).ok()
}
