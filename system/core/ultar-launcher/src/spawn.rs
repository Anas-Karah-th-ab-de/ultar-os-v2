//! Starting a cell's helper process and watching it: the status pipe tells
//! the app's process id, when it is about to run and how it ended; its
//! standard output and error are cut into lines for the log service.

use crate::cell::{CellFailure, CellPlan, StatusLine, CELL_ARG, STATUS_ENV};
use std::fs::File;
use std::io::{PipeReader, Read};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::Exit;
use ultar_init::output::LineCutter;
use ultar_service::log::output::Stream;

/// How long a cell may take from the start of the helper to `READY`.
pub const START_DEADLINE: Duration = Duration::from_secs(10);

/// A started helper.
#[derive(Debug)]
pub struct Spawned {
    child: Child,
    status: Lines,
    out: Lines,
    err: Lines,
    /// An end that arrived together with `READY` (a very short run).
    early_exit: Option<Exit>,
    /// The way back to an app whose lines are passed on ([`RELAY_MARK`]).
    back: Option<Back>,
    /// The launcher's end of the cell's files channel ([`Input::Files`], [`Input::Relay`]).
    files: Option<UnixStream>,
    /// The launcher's end of the lines for further windows ([`Input::More`]).
    more: Option<UnixStream>,
}

/// What a cell gets as its standard input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    /// Nothing.
    Null,
    /// The way back of an Android app whose lines are passed on ([`RELAY_MARK`]), and ahead of it the
    /// files channel ([`ultar_bus::cellfiles::ARRIVES`]).
    Relay,
    /// The files channel of an app from another system ([`crate::cellfiles`]).
    Files,
    /// The lines for further windows of a running app ([`crate::cell::more`]).
    More,
}

/// Start of an output line an Android app's runtime writes for the system
/// (`foreign.android_line`); such a line is passed on, never logged.
pub const RELAY_MARK: &str = "@ultar ";

/// The way back to an app whose lines are passed on: one answer line on its standard
/// input. The app's cell has no bus; this way, its output and the files channel are all it has.
#[derive(Clone, Debug)]
pub struct Back(Arc<Mutex<Option<File>>>);

impl Back {
    fn to(app: OwnedFd) -> Self {
        Self(Arc::new(Mutex::new(Some(File::from(app)))))
    }

    /// Writes `answer` as one line: only a plain line reaches the app (lower-case letters,
    /// digits, spaces, `.` and `-`, bounded – `android_answer_ok`), whatever the answering
    /// service wrote (anything else becomes `error`).
    pub fn write(&self, answer: &str) {
        use std::io::Write;
        let plain = ultar_bus::messages::foreign::android_answer_ok(answer);
        let line = format!("{}\n", if plain { answer } else { "error" });
        let mut pipe = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let lost = pipe
            .as_mut()
            .is_some_and(|p| p.write_all(line.as_bytes()).is_err());
        if lost {
            // the app is gone: nothing is written to a dead pipe again
            *pipe = None;
        }
    }
}

/// Lines from one pipe.
#[derive(Debug)]
struct Lines {
    pipe: Option<PipeReader>,
    cutter: LineCutter,
}

impl Lines {
    fn new(pipe: PipeReader) -> Self {
        Self {
            pipe: Some(pipe),
            cutter: LineCutter::default(),
        }
    }

    fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.pipe.as_ref().map(AsFd::as_fd)
    }

    /// Reads what is there; at the end of the stream the pipe is closed and
    /// the unfinished line delivered.
    fn read(&mut self, mut line: impl FnMut(String)) {
        let mut buffer = [0u8; 4096];
        let Some(pipe) = &mut self.pipe else { return };
        match pipe.read(&mut buffer) {
            Ok(0) | Err(_) => {
                self.pipe = None;
                self.cutter.finish(line);
            }
            Ok(n) => self.cutter.push(&buffer[..n], &mut line),
        }
    }
}

/// What the watcher reports.
pub trait Events: Send + Sync {
    /// One line of the app's output.
    fn line(&self, stream: Stream, text: &str);
    /// The instance ended.
    fn ended(&self, exit: Exit);
    /// A line for the system of an app whose lines are passed on (without the mark);
    /// the answer goes to `back`. Must not block: the same thread reads the app's output.
    fn relay(&self, _line: &str, back: &Back) {
        back.write("error");
    }
}

/// The standard input of an Android app's cell: its end, the way back into it and the launcher's end
/// of the files channel, whose other end lies in it already.
fn relay_input() -> std::io::Result<(OwnedFd, Back, UnixStream)> {
    let (own, cell) = UnixStream::pair()?;
    let (files, of_cell) = UnixStream::pair()?;
    ultar_bus::cellfiles::send_ahead(&own, &of_cell)?;
    Ok((cell.into(), Back::to(own.into()), files))
}

/// Starts `helper --cell <plan>` with `env` (and nothing else of this
/// process's environment) and pipes for status, output and error.
pub fn spawn(
    helper: &Path,
    plan: &CellPlan,
    env: &[(String, String)],
    input: Input,
) -> std::io::Result<Spawned> {
    let (status, status_end) = std::io::pipe()?;
    let (out, out_end) = std::io::pipe()?;
    let (err, err_end) = std::io::pipe()?;
    ultar_sys::set_inherited(&status_end, true)
        .map_err(|e| std::io::Error::from_raw_os_error(e.0))?;
    let (mut back, mut files, mut more) = (None, None, None);
    let stdin = match input {
        Input::Null => Stdio::null(),
        Input::Relay => {
            let (cell, way, own) = relay_input()?;
            (back, files) = (Some(way), Some(own));
            Stdio::from(cell)
        }
        Input::Files => {
            let (own, cell) = UnixStream::pair()?;
            files = Some(own);
            Stdio::from(OwnedFd::from(cell))
        }
        Input::More => {
            let (own, cell) = UnixStream::pair()?;
            // a cell that reads nothing never holds the launcher up
            own.set_nonblocking(true)?;
            more = Some(own);
            Stdio::from(OwnedFd::from(cell))
        }
    };
    let child = Command::new(helper)
        .arg(CELL_ARG)
        .args(plan.to_args())
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .env(STATUS_ENV, status_end.as_raw_fd().to_string())
        .stdin(stdin)
        .stdout(Stdio::from(out_end))
        .stderr(Stdio::from(err_end))
        .spawn();
    drop(status_end);
    Ok(Spawned {
        child: child?,
        back,
        files,
        more,
        status: Lines::new(status),
        out: Lines::new(out),
        err: Lines::new(err),
        early_exit: None,
    })
}

/// How the start of a cell went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handshake {
    /// The app runs with this process id.
    Running(u32),
    /// A stage failed before the app ran.
    Failed(CellFailure),
    /// The helper ended or did not answer in time (it was killed).
    Lost,
}

impl Spawned {
    /// Waits for `READY` (or a failure) until `deadline`.
    pub fn handshake(&mut self, deadline: Instant) -> Handshake {
        let (mut pid, mut ready) = (None, false);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(fd) = self.status.fd() else { break };
            match ultar_sys::poll_readable(&[fd], Some(left)) {
                Ok(answer) if answer.first() == Some(&true) => {}
                _ => break,
            }
            let mut lines = Vec::new();
            self.status.read(|l| lines.push(l));
            for line in lines {
                match StatusLine::parse(&line) {
                    Some(StatusLine::Cell(p)) => pid = Some(p),
                    Some(StatusLine::Ready) => ready = true,
                    Some(StatusLine::Fail(failure)) => {
                        self.early_exit = Some(Exit::Setup(failure as i32));
                        return Handshake::Failed(failure);
                    }
                    Some(StatusLine::Exit(code)) => {
                        self.early_exit = self.early_exit.or(Some(Exit::Code(code)));
                    }
                    Some(StatusLine::Signal(s)) => {
                        self.early_exit = self.early_exit.or(Some(Exit::Signal(s)));
                    }
                    None => {}
                }
            }
            if let (true, Some(pid)) = (ready, pid) {
                return Handshake::Running(pid);
            }
        }
        self.abort();
        self.early_exit = Some(Exit::Setup(CellFailure::Spawn as i32));
        Handshake::Lost
    }

    /// The launcher's end of the files channel (once).
    pub fn take_files(&mut self) -> Option<UnixStream> {
        self.files.take()
    }

    /// The launcher's end of the lines for further windows (once).
    pub fn take_more(&mut self) -> Option<UnixStream> {
        self.more.take()
    }

    /// Process id of stage 1 – the launcher's own child: the only process
    /// it signals. Its number stays its own until the watcher reaps it,
    /// which it does only after it reported the end.
    pub fn helper(&self) -> u32 {
        self.child.id()
    }

    /// Asks stage 1 to end the whole cell at once (a start that timed out
    /// or was given up): it kills the cell's pid 1, which ends the cell.
    pub fn abort(&self) {
        let _ =
            ultar_sys::cell::send_signal(self.child.id(), ultar_sys::cell::StopSignal::KillRequest);
    }

    /// Watches the instance on a thread of its own until its output ends.
    pub fn watch(self, events: Arc<dyn Events>) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("ultar-launcher-watch".into())
            .stack_size(128 * 1024)
            .spawn(move || self.run(events.as_ref()))
            .map(|_| ())
    }

    fn run(mut self, events: &dyn Events) {
        let mut exit = self.early_exit.take();
        let mut reported = false;
        while self.status.pipe.is_some() || self.out.pipe.is_some() || self.err.pipe.is_some() {
            let Some(flags) = self.readable() else { break };
            if flags[0] {
                // the first end reported wins (a stage's failure before the
                // end stage 1 reports for it)
                self.status.read(|line| {
                    let end = match StatusLine::parse(&line) {
                        Some(StatusLine::Exit(code)) => Some(Exit::Code(code)),
                        Some(StatusLine::Signal(signal)) => Some(Exit::Signal(signal)),
                        Some(StatusLine::Fail(failure)) => Some(Exit::Setup(failure as i32)),
                        _ => None,
                    };
                    exit = exit.or(end);
                });
            }
            if flags[1] {
                let back = self.back.as_ref();
                self.out
                    .read(|line| match (back, line.strip_prefix(RELAY_MARK)) {
                        (Some(back), Some(rest)) => events.relay(rest, back),
                        _ => events.line(Stream::Out, &line),
                    });
            }
            if flags[2] {
                self.err.read(|line| events.line(Stream::Err, &line));
            }
            if self.status.pipe.is_none() && !reported {
                reported = true;
                self.finish(exit, events);
            }
        }
        if !reported {
            self.finish(exit, events);
        }
    }

    /// Which of status, output and error can be read (waits for one).
    fn readable(&self) -> Option<[bool; 3]> {
        let slots = [self.status.fd(), self.out.fd(), self.err.fd()];
        let open: Vec<BorrowedFd<'_>> = slots.iter().flatten().copied().collect();
        let mut answers = ultar_sys::poll_readable(&open, None).ok()?.into_iter();
        Some(slots.map(|slot| slot.is_some() && answers.next().unwrap_or(false)))
    }

    /// Reports the end, **then** reaps stage 1 (until then its process id
    /// cannot be reused, so a signal the launcher sends meanwhile reaches
    /// it and nobody else). Stage 1 always reports the end; a stage 1 that
    /// ended without a word is a lost helper (`Setup(117)`).
    fn finish(&mut self, exit: Option<Exit>, events: &dyn Events) {
        events.ended(exit.unwrap_or(Exit::Setup(CellFailure::Spawn as i32)));
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod back_tests {
    use super::*;

    #[test]
    fn only_one_plain_line_per_answer_reaches_the_app() {
        let mut child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let back = Back::to(child.stdin.take().unwrap().into());
        back.write("granted");
        back.write("denied\ngranted");
        back.write("GRANTED");
        back.write("");
        back.write(&"a".repeat(1025));
        back.write("fix 36.2021000 -37.1343000 410.0 8.5 0.00 0.0 1795173021509");
        back.write("list end d8a3 2b39");
        back.write("list end \u{1b}[2J");
        back.write("list end\rgranted");
        *back.0.lock().unwrap() = None; // closes the pipe: cat ends
        let mut seen = String::new();
        child
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut seen)
            .unwrap();
        let _ = child.wait();
        assert_eq!(
            seen,
            "granted\nerror\nerror\nerror\nerror\n\
             fix 36.2021000 -37.1343000 410.0 8.5 0.00 0.0 1795173021509\n\
             list end d8a3 2b39\nerror\nerror\n"
        );
        back.write("granted"); // nothing to write to: no panic
    }

    #[test]
    fn the_files_channel_of_an_android_app_comes_ahead_of_its_lines() {
        use ultar_bus::cellfiles::{arrived, Ask, Channel};
        use ultar_bus::messages::filepick::Purpose;
        let (cell, back, own) = relay_input().unwrap();
        back.write("granted");
        // the bridge takes the channel and leaves the rest to the app
        let bridge = Channel::new(arrived(cell.as_fd()).unwrap());
        let ask = Ask::Pick {
            id: 7,
            purpose: Purpose::Edit,
            name: String::new(),
        };
        bridge.ask(&ask, None).unwrap();
        assert_eq!(Channel::new(own).next_ask().unwrap().unwrap().0, ask);
        drop(back);
        let mut seen = String::new();
        File::from(cell).read_to_string(&mut seen).unwrap();
        assert_eq!(seen, "granted\n");
    }
}
