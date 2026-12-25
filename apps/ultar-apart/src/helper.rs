//! The app's side: the helper process, one question at a time.

use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use ultar_sys::memory::Room;

/// How long one wait on the socket lasts at most: so often `stop` is asked.
const TICK: Duration = Duration::from_millis(100);

/// Why there is no answer. The helper is gone then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// It could not be started.
    Start,
    /// It took longer than it may.
    Slow,
    /// The app did not want the answer any more.
    Stopped,
    /// It broke off, or its answer was none.
    Broken,
}

/// The helper process. Dropping it ends it.
#[derive(Debug)]
pub struct Helper {
    child: Child,
    socket: UnixStream,
    lost: Option<Lost>,
}

/// One question's bounds.
struct Wait<'a> {
    until: Instant,
    stop: &'a dyn Fn() -> bool,
    lost: Option<Lost>,
}

impl Wait<'_> {
    /// A wait on the socket ended without anything: whether to go on.
    fn again(&mut self) -> bool {
        self.lost = if (self.stop)() {
            Some(Lost::Stopped)
        } else {
            (Instant::now() >= self.until).then_some(Lost::Slow)
        };
        self.lost.is_none()
    }

    /// Repeats `act` until something went over, the time is up or the app stops.
    fn keep<T>(&mut self, mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        use io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
        loop {
            match act() {
                Err(e) if matches!(e.kind(), WouldBlock | TimedOut | Interrupted) => {
                    if !self.again() {
                        return Err(io::Error::other("ended"));
                    }
                }
                done => return done,
            }
        }
    }
}

/// The socket within one question's bounds.
struct Bounded<'a, 'b>(&'a mut UnixStream, &'a mut Wait<'b>);

impl Read for Bounded<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Bounded(socket, wait) = self;
        if !wait.again() {
            return Err(io::Error::other("ended"));
        }
        wait.keep(|| socket.read(buf))
    }
}

impl Write for Bounded<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Bounded(socket, wait) = self;
        if !wait.again() {
            return Err(io::Error::other("ended"));
        }
        wait.keep(|| socket.write(buf))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Helper {
    /// Starts `program` with the one argument `flag`, by which it knows that it is the helper
    /// (its `main` calls [`crate::serve`]).
    pub fn start(program: &Path, flag: &str) -> Result<Helper, Lost> {
        Helper::sharing(program, flag, None, None)
    }

    /// As [`Helper::start`]; the helper gets memory it shares with the app: one room to read a
    /// question from (its standard error), one to write an answer into (its standard output).
    pub(crate) fn sharing(
        program: &Path,
        flag: &str,
        question: Option<&Room>,
        answer: Option<&Room>,
    ) -> Result<Helper, Lost> {
        let handed = |room: Option<&Room>| match room {
            Some(room) => room.file().try_clone().map(Stdio::from),
            None => Ok(Stdio::null()),
        };
        let start = || {
            let (socket, theirs) = UnixStream::pair()?;
            socket.set_read_timeout(Some(TICK))?;
            socket.set_write_timeout(Some(TICK))?;
            let child = Command::new(program)
                .arg(flag)
                .env_clear()
                .current_dir("/")
                .stdin(Stdio::from(OwnedFd::from(theirs)))
                .stdout(handed(answer)?)
                .stderr(handed(question)?)
                .spawn()?;
            Ok::<_, io::Error>(Helper {
                child,
                socket,
                lost: None,
            })
        };
        start().map_err(|_| Lost::Start)
    }

    /// Hands `question` over and waits for the answer, of at most `most` bytes, no longer than
    /// `time` and only while `stop` says no. After an error the helper is gone; every further
    /// question gets the same error.
    pub fn ask(
        &mut self,
        question: &[u8],
        most: usize,
        time: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, Lost> {
        if let Some(lost) = self.lost {
            return Err(lost);
        }
        let mut wait = Wait {
            until: Instant::now() + time,
            stop,
            lost: None,
        };
        let mut wire = Bounded(&mut self.socket, &mut wait);
        let answer = crate::put(&mut wire, question).and_then(|()| crate::take(&mut wire, most));
        answer.map_err(|_| {
            let lost = wait.lost.unwrap_or(Lost::Broken);
            self.end();
            self.lost = Some(lost);
            lost
        })
    }

    /// The helper's process id (tests look whether it is gone).
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    fn end(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.end();
    }
}
