//! RAR archives: unpacked and looked into through `ultar-unrar`, a process of its own without
//! rights (see `src/bin/ultar-unrar.rs`). Files opens the archive itself (below a granted area,
//! without following a link), hands the descriptor over as the program's standard input and
//! reads frames (`unrar_wire`) from a socket pair. Everything the frames say is hostile input:
//! names go through the same checked walk as every other archive (`archive::parts_of`), the
//! bounds of `archive` (entries, unpacked bytes) hold, links are never made, and a program that
//! stops answering is ended.

use super::archive::{note, parts_of, Unpack};
use super::archive_more::Listing;
use super::rar_set::Set;
use super::FsError;
use crate::unrar_wire::{read_frame, write_password, Failure, Frame, Kind};
use std::io::{self, BufReader, Read};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use ultar_sys::fdpass::send_with_fds;

/// The program's name, beside Files' own program.
pub const PROGRAM: &str = "ultar-unrar";
/// How long the program may stay silent before it counts as stuck and is ended.
const SILENCE: Duration = Duration::from_secs(60);
/// One wait on the socket (the person's cancel is looked at in between).
const TICK: Duration = Duration::from_millis(250);

static PROGRAM_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Uses `path` as the unpacker (tests: the program Cargo built). Set once, before the first use.
#[doc(hidden)]
pub fn use_program(path: PathBuf) {
    let _ = PROGRAM_PATH.set(path);
}

/// The unpacker: set by [`use_program`], else beside Files' own program.
fn program() -> Option<PathBuf> {
    if let Some(p) = PROGRAM_PATH.get() {
        return Some(p.clone());
    }
    let own = std::env::current_exe().ok()?;
    Some(own.with_file_name(PROGRAM))
}

/// What a stop of the program means for Files.
fn error_of(why: Failure) -> FsError {
    match why {
        Failure::TooLarge => FsError::Memory,
        Failure::Io => FsError::Io,
        Failure::BadPassword => FsError::WrongPassword,
        // damaged, locked, wrong password, unsupported: the archive could not be read
        _ => FsError::BadRecord,
    }
}

/// One run of the program.
struct Run {
    child: Child,
    socket: BufReader<UnixStream>,
    /// The last frame came before this moment.
    heard: Instant,
    /// The program stopped (failure or done); nothing more is read.
    over: bool,
}

impl Run {
    fn start(
        archive: std::fs::File,
        set: Option<Set>,
        extract: bool,
        password: Option<&str>,
    ) -> Result<Self, FsError> {
        let program = program().ok_or(FsError::NotFound)?;
        if !program.is_file() {
            return Err(FsError::NotFound);
        }
        let (mine, theirs) = UnixStream::pair().map_err(|e| FsError::from_io(&e))?;
        let child = Command::new(&program)
            .arg(if extract { "extract" } else { "list" })
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::from(archive))
            .stdout(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| FsError::from_io(&e))?;
        let run = Run {
            child,
            socket: BufReader::with_capacity(
                1 << 20,
                mine.try_clone().map_err(|e| FsError::from_io(&e))?,
            ),
            heard: Instant::now(),
            over: false,
        };
        let mut writing = mine;
        // the first byte says whether a set follows; its folder travels with that byte
        let sent = match &set {
            Some(set) => send_with_fds(writing.as_fd(), b"V", &[set.dir.as_fd()])
                .and_then(|_| write_password(&mut writing, Some(&set.name))),
            None => send_with_fds(writing.as_fd(), b"-", &[]).map(|_| ()),
        };
        sent.map_err(|_| FsError::Io)?;
        write_password(&mut writing, password).map_err(|_| FsError::Io)?;
        run.socket
            .get_ref()
            .set_read_timeout(Some(TICK))
            .map_err(|e| FsError::from_io(&e))?;
        Ok(run)
    }

    /// The next frame; a stuck program, a broken frame or a cancel ends the run.
    fn next(&mut self, cancelled: &mut dyn FnMut() -> bool) -> Result<Frame, FsError> {
        if self.over {
            return Err(FsError::BadRecord);
        }
        let mut waiting = Waiting {
            socket: &mut self.socket,
            heard: &mut self.heard,
            cancelled,
            stopped: false,
        };
        let frame = read_frame(&mut waiting);
        let stopped = waiting.stopped;
        self.over = !matches!(&frame, Ok(f) if !matches!(f, Frame::Fail(_) | Frame::Done));
        frame.map_err(|_| match stopped {
            true => FsError::Cancelled,
            false => self.silent_end(),
        })
    }

    /// Why the program stopped without a last word: the kernel ended it because the memory of
    /// Files' cell was used up (signal 9, which Files itself sends only on `drop`), or it broke.
    fn silent_end(&mut self) -> FsError {
        use std::os::unix::process::ExitStatusExt;
        let until = Instant::now() + TICK;
        loop {
            match self.child.try_wait() {
                Ok(Some(end)) if end.signal() == Some(9) => return FsError::Memory,
                Ok(None) if Instant::now() < until => std::thread::sleep(TICK / 50),
                _ => return FsError::BadRecord,
            }
        }
    }
}

/// The socket as a frame is read from it: the time-out of one wait ([`TICK`]) is only the moment
/// to look at the person's cancel. A frame may arrive in pieces with any pause between them (a
/// busy computer, a full disk); what was read of it is never lost, and only [`SILENCE`] ends it.
struct Waiting<'a> {
    socket: &'a mut BufReader<UnixStream>,
    heard: &'a mut Instant,
    cancelled: &'a mut dyn FnMut() -> bool,
    /// The person cancelled.
    stopped: bool,
}

impl Read for Waiting<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.socket.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    self.stopped = (self.cancelled)();
                    if self.stopped || self.heard.elapsed() > SILENCE {
                        return Err(io::Error::other("unrar: stopped"));
                    }
                }
                read => {
                    *self.heard = Instant::now();
                    return read;
                }
            }
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // done or not: the program never outlives what Files does with it
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The data of the current file, frame by frame, up to its end.
struct Data<'a> {
    run: &'a mut Run,
    held: Vec<u8>,
    at: usize,
    ended: bool,
    failed: Option<FsError>,
}

impl Read for Data<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.at == self.held.len() {
            if self.ended {
                return Ok(0);
            }
            match self.run.next(&mut || false) {
                Ok(Frame::Data(bytes)) => {
                    self.held = bytes;
                    self.at = 0;
                }
                Ok(Frame::End) => self.ended = true,
                Ok(Frame::Fail(why)) => {
                    let e = error_of(why);
                    self.failed = Some(e);
                    return Err(io::Error::other("unrar: failed"));
                }
                broken => {
                    self.failed = Some(broken.err().unwrap_or(FsError::BadRecord));
                    self.run.over = true;
                    return Err(io::Error::other("unrar: broken frame"));
                }
            }
        }
        let n = buf.len().min(self.held.len() - self.at);
        buf[..n].copy_from_slice(&self.held[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Data<'_> {
    /// Reads what is left of the file without keeping it (an entry Files refused).
    fn skip(&mut self) -> Result<(), FsError> {
        let mut sink = [0u8; 64 * 1024];
        loop {
            match self.read(&mut sink) {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(_) => return Err(self.failed.unwrap_or(FsError::BadRecord)),
            }
        }
    }
}

/// Unpacks a RAR archive through the program.
pub(super) fn unrar(
    unpack: &mut Unpack<'_, '_>,
    archive: std::fs::File,
    set: Option<Set>,
    password: Option<&str>,
    failed: &mut Vec<FsError>,
) -> Result<(), FsError> {
    let mut run = Run::start(archive, set, true, password)?;
    loop {
        let frame = run.next(&mut || unpack.cancelled())?;
        let (kind, packed, written, name) = match frame {
            Frame::Done => return Ok(()),
            Frame::Fail(why) => return Err(error_of(why)),
            Frame::Entry {
                kind,
                packed,
                written,
                name,
                ..
            } => (kind, packed, written, name),
            // data or an end outside a file: a broken program
            _ => return Err(FsError::BadRecord),
        };
        unpack.entry()?;
        unpack.read_more(packed);
        let date = super::dates::of_rar(written);
        match kind {
            Kind::Folder => note(
                parts_of(&name).and_then(|p| unpack.made(&p, date)),
                failed,
            )?,
            Kind::Link | Kind::Locked => failed.push(FsError::Link),
            Kind::File => {
                let mut data = Data {
                    run: &mut run,
                    held: Vec::new(),
                    at: 0,
                    ended: false,
                    failed: None,
                };
                let one = parts_of(&name).and_then(|parts| unpack.file(&parts, date, &mut data));
                // a stop of the program inside a file ends the archive
                if let Some(e) = data.failed {
                    failed.push(e);
                    return Err(e);
                }
                let refused = one.is_err();
                // cancelled, disk full, a bound reached: the archive ends here
                note(one, failed)?;
                // a refused entry (bad name, a file in the way) only skips its bytes
                if refused && !data.ended {
                    data.skip()?;
                }
            }
        }
    }
}

/// The entries of a RAR archive, without unpacking anything.
pub(super) fn list(archive: std::fs::File, set: Option<Set>) -> Result<Listing, FsError> {
    let mut run = Run::start(archive, set, false, None)?;
    let mut out = Listing::default();
    loop {
        match run.next(&mut || false)? {
            Frame::Entry {
                kind, size, name, ..
            } => {
                if !out.take(&name, size, kind == Kind::Folder) {
                    return Ok(out);
                }
            }
            Frame::Done => return Ok(out),
            Frame::Fail(why) => return Err(error_of(why)),
            _ => return Err(FsError::BadRecord),
        }
    }
}

/// Whether a RAR archive needs a password: its list of names is locked, or a file in it is.
pub(super) fn locked(archive: std::fs::File, set: Option<Set>) -> bool {
    let Ok(mut run) = Run::start(archive, set, false, None) else {
        return false;
    };
    let mut seen = 0usize;
    loop {
        match run.next(&mut || false) {
            Ok(Frame::Entry { kind, .. }) => {
                if kind == Kind::Locked {
                    return true;
                }
                seen += 1;
                if seen >= super::archive_more::MAX_LISTED {
                    return false;
                }
            }
            Ok(Frame::Fail(Failure::NeedPassword)) => return true,
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unrar_wire::write_frame;
    use std::io::Write;

    /// A run whose program is the other end of the pair, held by the test.
    fn run() -> (Run, UnixStream) {
        run_of("true")
    }

    fn run_of(shell: &str) -> (Run, UnixStream) {
        let (mine, theirs) = UnixStream::pair().unwrap();
        mine.set_read_timeout(Some(TICK)).unwrap();
        let run = Run {
            child: Command::new("/bin/sh").args(["-c", shell]).spawn().unwrap(),
            socket: BufReader::with_capacity(1 << 20, mine),
            heard: Instant::now(),
            over: false,
        };
        (run, theirs)
    }

    #[test]
    fn a_frame_that_arrives_in_pieces_with_pauses_is_read_whole() {
        let (mut run, mut program) = run();
        // (the byte after the pause is a tag of its own when the frame's start was lost)
        let frames = [Frame::Data(vec![b'E'; 3000]), Frame::End, Frame::Done];
        let mut bytes = Vec::new();
        for frame in &frames {
            write_frame(&mut bytes, frame).unwrap();
        }
        let writing = std::thread::spawn(move || {
            let mut from = 0;
            // inside the head and inside the data
            for to in [2, 1500, bytes.len()] {
                program.write_all(&bytes[from..to]).unwrap();
                std::thread::sleep(TICK * 2);
                from = to;
            }
        });
        for frame in &frames {
            assert_eq!(run.next(&mut || false).as_ref(), Ok(frame));
        }
        writing.join().unwrap();
        assert_eq!(run.next(&mut || false), Err(FsError::BadRecord), "over");
    }

    #[test]
    fn a_cancel_is_seen_inside_a_frame() {
        let (mut run, mut program) = run();
        program.write_all(b"D\x10\0").unwrap();
        assert_eq!(run.next(&mut || true), Err(FsError::Cancelled));
        assert_eq!(run.next(&mut || false), Err(FsError::BadRecord));
    }
    /// OFFEN-PLAN 9.8a: a dictionary above the bound, or an unpacker the kernel ended because the
    /// cell's memory was used up, is said as that – never as a damaged archive.
    #[test]
    fn an_archive_that_needs_too_much_memory_is_not_called_damaged() {
        assert_eq!(error_of(Failure::TooLarge), FsError::Memory);
        for (shell, want) in [
            ("sleep 0.05; kill -9 $$", FsError::Memory),
            ("sleep 0.05; exit 1", FsError::BadRecord),
            ("kill -11 $$", FsError::BadRecord),
        ] {
            let (mut run, mut program) = run_of(shell);
            program.write_all(b"D\x10\0").unwrap();
            drop(program);
            let mut data = Data {
                run: &mut run,
                held: Vec::new(),
                at: 0,
                ended: false,
                failed: None,
            };
            assert!(data.read(&mut [0; 16]).is_err());
            assert_eq!(data.failed, Some(want), "{shell}");
        }
    }
}
