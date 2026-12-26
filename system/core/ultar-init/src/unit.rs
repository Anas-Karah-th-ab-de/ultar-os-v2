//! One service under supervision: its state, its process and the pipes
//! init reads from it.

use crate::output::LineCutter;
use crate::spec::ServiceSpec;
use std::collections::VecDeque;
use std::io::{PipeReader, Read};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{Exit, ServiceState};
use ultar_service::log::output::Stream;
use ultar_service::ready::{MAX_LINE, MAX_UNKNOWN};
use ultar_service::ReadyEvent;

/// A run that lasted shorter than this and failed counts towards the
/// crash-loop limit.
pub const STABLE_AFTER: Duration = Duration::from_secs(10);
/// Short failed runs in a row after which a service is given up.
pub const CRASH_LIMIT: usize = 10;
/// Longest pause before a restart.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Rest after a crash loop of what is not given up for good: then a driver process
/// (`restart = "driver"`) is started again, and a service that something wakes by the next call.
pub const CRASH_REST: Duration = Duration::from_secs(300);

/// Where a service is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitState {
    /// Waits for its dependencies.
    Waiting,
    /// Started, readiness not yet reported.
    Starting {
        /// Deadline for `READY`.
        deadline: Instant,
    },
    /// Running (and ready).
    Running,
    /// Stop sent.
    Stopping {
        /// When the hard end follows.
        deadline: Instant,
        /// Whether the hard end was sent.
        killed: bool,
    },
    /// Waits before the next start.
    Backoff {
        /// When it starts again.
        until: Instant,
    },
    /// A one-shot service ended.
    Done {
        /// Whether it ended with success.
        ok: bool,
    },
    /// Stopped on request or never started.
    Stopped,
    /// Given up.
    Failed,
}

impl UnitState {
    /// The state as the bus reports it.
    pub const fn public(self) -> ServiceState {
        match self {
            Self::Waiting => ServiceState::Waiting,
            Self::Starting { .. } => ServiceState::Starting,
            Self::Running => ServiceState::Running,
            Self::Stopping { .. } => ServiceState::Stopping,
            Self::Backoff { .. } => ServiceState::Backoff,
            Self::Done { .. } => ServiceState::Done,
            Self::Stopped => ServiceState::Stopped,
            Self::Failed => ServiceState::Failed,
        }
    }
}

/// What a pipe of a service delivered.
#[derive(Debug, PartialEq, Eq)]
pub enum PipeNews {
    /// Lines of output.
    Lines(Vec<String>),
    /// The service reported an event.
    Ready(Vec<ReadyEvent>),
    /// The pipe ended (or broke the protocol and was closed).
    Closed,
}

/// The readiness pipe of a starting service.
#[derive(Debug)]
pub struct ReadyPipe {
    reader: PipeReader,
    line: Vec<u8>,
    unknown: usize,
}

/// An output pipe of a service.
#[derive(Debug)]
pub struct OutputPipe {
    reader: PipeReader,
    cutter: LineCutter,
    /// Which stream it is.
    pub stream: Stream,
}

/// A running process of a service.
#[derive(Debug)]
pub struct Run {
    /// Its process id (also its process group: the launcher starts a
    /// session).
    pub pid: u32,
    /// When it was started.
    pub since: Instant,
    /// Its memory group.
    pub group: Option<PathBuf>,
    /// Readiness pipe, while open.
    pub ready: Option<ReadyPipe>,
    /// Output pipes, while open.
    pub outputs: Vec<OutputPipe>,
    /// The last line it wrote: why a one-time step failed.
    pub last_line: Option<String>,
}

/// Makes the read end of a service's pipe non-blocking: init (PID 1) must never wait for a
/// service. A pipe reported readable may hold nothing any more when it is read (the readable
/// set of one wait is worked through while other events change the services); a blocking read
/// then stopped init for good (QEMU, 05.12.2026: init blocked in `read` after `ready agentd`).
fn never_block(reader: &PipeReader) {
    use nix::fcntl::{fcntl, FcntlArg, OFlag};
    use std::os::fd::AsRawFd;
    let fd = reader.as_raw_fd();
    let flags = fcntl(fd, FcntlArg::F_GETFL).map_or(OFlag::empty(), OFlag::from_bits_truncate);
    let _ = fcntl(fd, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK));
}

/// A read that found nothing (yet): no news, not the end of the pipe.
fn nothing_yet(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
    )
}

impl ReadyPipe {
    /// Wraps the read end of a readiness pipe (made non-blocking).
    pub fn new(reader: PipeReader) -> Self {
        never_block(&reader);
        Self {
            reader,
            line: Vec::new(),
            unknown: 0,
        }
    }

    /// The pipe's descriptor, for `poll`.
    pub fn reader(&self) -> &PipeReader {
        &self.reader
    }

    /// Reads once (the pipe was reported readable).
    pub fn read(&mut self) -> PipeNews {
        let mut buffer = [0u8; 256];
        let count = match self.reader.read(&mut buffer) {
            Err(error) if nothing_yet(&error) => return PipeNews::Ready(Vec::new()),
            Ok(0) | Err(_) => return PipeNews::Closed,
            Ok(count) => count,
        };
        let mut events = Vec::new();
        for &byte in buffer.iter().take(count) {
            if byte != b'\n' {
                self.line.push(byte);
                if self.line.len() > MAX_LINE {
                    return PipeNews::Closed;
                }
                continue;
            }
            match ReadyEvent::parse(&self.line) {
                Some(event) => events.push(event),
                None => self.unknown += 1,
            }
            self.line.clear();
            if self.unknown > MAX_UNKNOWN {
                return PipeNews::Closed;
            }
        }
        PipeNews::Ready(events)
    }
}

impl OutputPipe {
    /// Wraps the read end of an output pipe (made non-blocking).
    pub fn new(reader: PipeReader, stream: Stream) -> Self {
        never_block(&reader);
        Self {
            reader,
            cutter: LineCutter::default(),
            stream,
        }
    }

    /// The pipe's descriptor, for `poll`.
    pub fn reader(&self) -> &PipeReader {
        &self.reader
    }

    /// Reads once (the pipe was reported readable).
    pub fn read(&mut self) -> PipeNews {
        let mut buffer = [0u8; 4096];
        let mut lines = Vec::new();
        match self.reader.read(&mut buffer) {
            Err(error) if nothing_yet(&error) => PipeNews::Lines(lines),
            Ok(0) | Err(_) => {
                self.cutter.finish(|line| lines.push(line));
                if lines.is_empty() {
                    PipeNews::Closed
                } else {
                    PipeNews::Lines(lines)
                }
            }
            Ok(count) => {
                let bytes = buffer.get(..count).unwrap_or_default();
                self.cutter.push(bytes, |line| lines.push(line));
                PipeNews::Lines(lines)
            }
        }
    }
}

/// A service and everything init knows about it.
#[derive(Debug)]
pub struct Unit {
    /// Its definition.
    pub spec: ServiceSpec,
    /// Its state.
    pub state: UnitState,
    /// Starts after the first one, without those that woke it from its rest.
    pub restarts: u32,
    /// How the previous run ended.
    pub last_exit: Option<Exit>,
    /// Why it failed, when it did.
    pub reason: Option<String>,
    /// Its process, while one runs.
    pub run: Option<Run>,
    /// Start again once the requested stop is done.
    pub start_after_stop: bool,
    /// A call arrived while it ran without offering its name: start again once it ended.
    pub wake_again: bool,
    /// When a topic, a path or a timer last wanted it while it was running: one that ends
    /// right afterwards was already leaving and never heard of it.
    pub wanted: Option<Instant>,
    /// The process was ended because it failed (ready timeout, gave up
    /// before ready): its end counts as a failure, not as a stop.
    pub failing: bool,
    /// Its last run ended because nobody needed it: the next start is no restart.
    rested: bool,
    /// Ends of short failed runs, newest last.
    short_failures: VecDeque<Instant>,
    /// Starts so far.
    started: u32,
}

impl Unit {
    /// A unit for `spec`; manual services wait for a request.
    pub fn new(spec: ServiceSpec) -> Self {
        let state = if spec.life.manual {
            UnitState::Stopped
        } else {
            UnitState::Waiting
        };
        Self {
            spec,
            state,
            restarts: 0,
            last_exit: None,
            reason: None,
            run: None,
            start_after_stop: false,
            wake_again: false,
            wanted: None,
            failing: false,
            rested: false,
            short_failures: VecDeque::new(),
            started: 0,
        }
    }

    /// Counts a start.
    pub fn note_start(&mut self) {
        let woken = std::mem::take(&mut self.rested);
        if self.started > 0 && !woken {
            self.restarts = self.restarts.saturating_add(1);
        }
        self.started = self.started.saturating_add(1);
    }

    /// Starts so far.
    pub fn starts(&self) -> u32 {
        self.started
    }

    /// Whether its run, ending with `exit`, ends because nobody needs it (`idle_stop`).
    pub fn goes_to_rest(&self, exit: Exit) -> bool {
        let by_itself = self.state == UnitState::Running && !self.failing;
        by_itself && exit == Exit::Code(0) && self.spec.life.idle_stop.is_some()
    }

    /// Keeps how its run, which lasted `ran`, ended. A good one ends the row of failures.
    pub fn note_end(&mut self, exit: Exit, ran: Duration) {
        self.rested = self.goes_to_rest(exit);
        self.last_exit = Some(exit);
        let worked = exit == Exit::Code(0) && !self.failing && ran >= STABLE_AFTER;
        if self.rested || worked {
            self.reset_failures();
        }
    }

    /// Its state as the bus reports it: one that something wakes is not done or stopped but at
    /// rest.
    pub fn public(&self) -> ServiceState {
        let ended_well = matches!(
            self.state,
            UnitState::Stopped | UnitState::Done { ok: true }
        );
        if ended_well && !self.spec.life.wake.is_empty() {
            return ServiceState::Resting;
        }
        self.state.public()
    }

    /// Counts a failed run that lasted `ran`; returns the pause before the
    /// next start, or `None` when the crash-loop limit is reached.
    pub fn note_failure(&mut self, ran: Duration, now: Instant) -> Option<Duration> {
        if ran >= STABLE_AFTER {
            self.short_failures.clear();
        }
        self.short_failures.push_back(now);
        while self.short_failures.len() > CRASH_LIMIT {
            self.short_failures.pop_front();
        }
        let count = self.short_failures.len();
        if count >= CRASH_LIMIT {
            return None;
        }
        let shift = u32::try_from(count.saturating_sub(1)).unwrap_or(31).min(8);
        Some((Duration::from_millis(200) * (1 << shift)).min(MAX_BACKOFF))
    }

    /// Until when a service that something wakes stays down after a crash loop: from then on the
    /// next call gives it one more try (what crashed it, a picture for example, may be gone by
    /// then). `None`: it runs, or it was given up for good.
    pub fn rests_until(&self) -> Option<Instant> {
        let looped = self.state == UnitState::Failed && self.short_failures.len() >= CRASH_LIMIT;
        let woken = looped && !self.spec.life.wake.is_empty();
        let last = self.short_failures.back().filter(|_| woken)?;
        Some(*last + CRASH_REST)
    }

    /// Forgets earlier failures (a start on request, a good run).
    pub fn reset_failures(&mut self) {
        self.short_failures.clear();
        self.reason = None;
    }

    /// Whether its process runs.
    pub fn is_live(&self) -> bool {
        self.run.is_some()
    }

    /// Whether services ordered after it may start.
    pub fn satisfies_dependants(&self) -> bool {
        match self.state {
            UnitState::Running => !self.spec.life.oneshot,
            UnitState::Done { ok } => ok,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn unit() -> Unit {
        Unit::new(ServiceSpec::parse("exec = \"/bin/true\"", "t").unwrap())
    }

    #[test]
    fn back_off_grows_and_a_crash_loop_ends_the_restarts() {
        let mut unit = unit();
        let now = Instant::now();
        let short = Duration::from_millis(10);
        let pauses: Vec<Option<Duration>> = (0..CRASH_LIMIT)
            .map(|_| unit.note_failure(short, now))
            .collect();
        assert_eq!(pauses[0], Some(Duration::from_millis(200)));
        assert_eq!(pauses[1], Some(Duration::from_millis(400)));
        assert!(pauses[8].unwrap() <= MAX_BACKOFF);
        assert_eq!(pauses[CRASH_LIMIT - 1], None);
        // A long run in between starts the count anew.
        unit.reset_failures();
        assert!(unit.note_failure(STABLE_AFTER, now).is_some());
        assert_eq!(
            unit.note_failure(short, now),
            Some(Duration::from_millis(400))
        );
    }

    #[test]
    fn only_what_something_wakes_is_tried_again_after_a_crash_loop() {
        let woken = "exec = \"/bin/true\"\nmanual = true\nrestart = \"on-failure\"\n\
                     wake = [\"call:x\"]";
        let now = Instant::now();
        for (file, again) in [
            ("exec = \"/bin/true\"", None),
            (woken, Some(now + CRASH_REST)),
        ] {
            let mut unit = Unit::new(ServiceSpec::parse(file, "t").unwrap());
            // given up at its first start (no right to run at all): for good
            unit.state = UnitState::Failed;
            assert_eq!(unit.rests_until(), None);
            for _ in 0..CRASH_LIMIT {
                unit.note_failure(Duration::ZERO, now);
            }
            assert_eq!(unit.rests_until(), again);
            // a good run ends the row, a short one that ends well does not
            unit.state = UnitState::Running;
            unit.note_end(Exit::Code(0), Duration::from_secs(1));
            assert_eq!(unit.note_failure(Duration::ZERO, now), None);
            unit.note_end(Exit::Code(0), STABLE_AFTER);
            assert!(unit.note_failure(Duration::ZERO, now).is_some());
        }
    }

    #[test]
    fn restarts_count_from_the_second_start() {
        let mut unit = unit();
        unit.note_start();
        assert_eq!(unit.restarts, 0);
        unit.note_start();
        unit.note_start();
        assert_eq!(unit.restarts, 2);
        assert_eq!(UnitState::Failed.public(), ServiceState::Failed);
    }

    #[test]
    fn a_wake_from_rest_is_no_restart_and_a_sleeper_is_not_stopped() {
        let file = "exec = \"/bin/true\"\nmanual = true\nrestart = \"on-failure\"\n\
                    wake = [\"call:x\"]\nidle_stop = 60";
        let mut unit = Unit::new(ServiceSpec::parse(file, "t").unwrap());
        assert_eq!(unit.public(), ServiceState::Resting);
        let run = |unit: &mut Unit, exit, end| {
            unit.note_start();
            unit.state = UnitState::Running;
            unit.note_end(exit, Duration::from_secs(1));
            unit.state = end;
            (unit.starts(), unit.restarts, unit.public())
        };
        let done = UnitState::Done { ok: true };
        let rest = ServiceState::Resting;
        assert_eq!(run(&mut unit, Exit::Code(0), done), (1, 0, rest));
        assert_eq!(run(&mut unit, Exit::Code(0), done), (2, 0, rest));
        let failed = run(&mut unit, Exit::Code(1), UnitState::Failed);
        assert_eq!(failed, (3, 0, ServiceState::Failed));
        // the start after a failure is one
        assert_eq!(run(&mut unit, Exit::Code(0), done), (4, 1, rest));
    }

    #[test]
    fn readiness_lines_are_parsed_and_a_flooding_child_is_cut_off() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let mut pipe = ReadyPipe::new(reader);
        writer.write_all(b"HELLO\nREADY 42\n").unwrap();
        assert_eq!(
            pipe.read(),
            PipeNews::Ready(vec![ReadyEvent::Ready { pid: 42 }])
        );
        writer.write_all(&[b'x'; 200]).unwrap();
        assert_eq!(pipe.read(), PipeNews::Closed);
        drop(writer);
        let (reader, writer) = std::io::pipe().unwrap();
        drop(writer);
        assert_eq!(ReadyPipe::new(reader).read(), PipeNews::Closed);
    }

    #[test]
    fn an_empty_pipe_is_no_news_and_never_blocks_init() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let mut ready = ReadyPipe::new(reader);
        assert_eq!(ready.read(), PipeNews::Ready(Vec::new()));
        writer.write_all(b"READY 7\n").unwrap();
        assert_eq!(
            ready.read(),
            PipeNews::Ready(vec![ReadyEvent::Ready { pid: 7 }])
        );
        let (reader, writer) = std::io::pipe().unwrap();
        let mut output = OutputPipe::new(reader, Stream::Err);
        assert_eq!(output.read(), PipeNews::Lines(Vec::new()));
        drop(writer);
        assert_eq!(rest_until_closed(&mut output), Vec::<String>::new());
    }

    /// The case behind `rest_until_closed`: a copy of the writing end (here a clone, in CI the fork of a parallel
    /// test) keeps the pipe open after `drop` – the first read has nothing yet, the rest comes with the end.
    #[test]
    fn the_end_of_a_pipe_may_come_after_the_writer_is_dropped() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let copy = writer.try_clone().unwrap();
        let mut pipe = OutputPipe::new(reader, Stream::Out);
        writer.write_all(b"one\ntw").unwrap();
        drop(writer);
        assert_eq!(pipe.read(), PipeNews::Lines(vec!["one".into()]));
        assert_eq!(pipe.read(), PipeNews::Lines(Vec::new()));
        let later = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            drop(copy);
        });
        assert_eq!(rest_until_closed(&mut pipe), vec!["tw".to_string()]);
        later.join().unwrap();
    }

    /// Everything a pipe still gives until it reports `Closed`. A test of this process that forks in parallel holds
    /// a copy of the writing end until its child execs, so the end of the pipe may come a moment later than `drop`
    /// (CI 20.12.2026: `Lines([])` instead of the rest) – init itself just reads again on the next turn.
    fn rest_until_closed(pipe: &mut OutputPipe) -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut lines = Vec::new();
        loop {
            match pipe.read() {
                PipeNews::Closed => return lines,
                PipeNews::Lines(more) => lines.extend(more),
                other => panic!("{other:?}"),
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the pipe never ended: {lines:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn output_pipes_give_lines_and_the_rest_at_the_end() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let mut pipe = OutputPipe::new(reader, Stream::Out);
        writer.write_all(b"one\ntw").unwrap();
        assert_eq!(pipe.read(), PipeNews::Lines(vec!["one".into()]));
        drop(writer);
        assert_eq!(rest_until_closed(&mut pipe), vec!["tw".to_string()]);
    }
}
