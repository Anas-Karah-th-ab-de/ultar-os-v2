//! Files of the person for an app from another system (OFFEN-PLAN 9.6d,
//! `docs/archiv/integration/file-picker.md`).
//!
//! The launcher gives the bridge a channel ([`ultar_bus::cellfiles`]) as its standard input. The
//! bridge offers the app a session bus of its own cell ([`bus`]) with the file chooser portal
//! ([`portal`]); a choice reaches the app as a copy with a path ([`kept`]), and what the app saves
//! there goes back into the person's file. Everything runs with the app's own user: the bridge
//! can do nothing the app could not ask for itself.

pub mod bus;
pub mod kept;
pub mod portal;
pub mod wire;

use bus::Bus;
use kept::{Copies, Saver};
use portal::Portal;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::collections::VecDeque;
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ultar_bus::cellfiles::{Answer, Ask, Channel, CHANNEL_ENV};

/// Longest wait for the launcher's answer to a save.
const SAVE_WAIT: Duration = Duration::from_secs(10);
/// How often the copies are looked at while there are any.
const LOOK: Duration = Duration::from_millis(250);
/// Name of the bus socket in the runtime directory.
const SOCKET: &str = "bus";

type Told = (u32, Answer, Option<File>);

/// The channel, with the answers that came while another was awaited.
struct Line {
    channel: Channel,
    later: VecDeque<Told>,
    last: u32,
    open: bool,
}

impl Line {
    /// The next answer that is there.
    fn next(&mut self) -> Option<Told> {
        if let Some(told) = self.later.pop_front() {
            return Some(told);
        }
        while self.open && readable(self.channel.stream(), Duration::ZERO) {
            match self.channel.next_answer() {
                Ok(Some((id, answer, fd))) => return Some((id, answer, fd.map(File::from))),
                Ok(None) => {}
                Err(_) => self.open = false,
            }
        }
        None
    }

    fn ask(&mut self, ask: &Ask, file: Option<&File>) -> bool {
        self.open = self.open && self.channel.ask(ask, file.map(AsFd::as_fd)).is_ok();
        self.open
    }

    /// Asks and waits; any other answer is kept for later.
    fn asked(&mut self, ask: &Ask, file: Option<&File>) -> Option<(Answer, Option<File>)> {
        let mut others = std::mem::take(&mut self.later);
        let until = Instant::now() + SAVE_WAIT;
        let mut found = None;
        self.ask(ask, file);
        while self.open && found.is_none() && Instant::now() < until {
            readable(self.channel.stream(), Duration::from_millis(100));
            match self.next() {
                Some((id, answer, file)) if id == ask.id() => found = Some((answer, file)),
                Some(told) => others.push_back(told),
                None => {}
            }
        }
        self.later = others;
        found
    }

    /// A number for a save; the portal's questions count up from 1.
    fn number(&mut self) -> u32 {
        self.last = self.last.wrapping_add(1) | 1 << 31;
        self.last
    }
}

impl Saver for Line {
    fn save(&mut self, proof: &File, write: &mut dyn FnMut(&mut File) -> bool) -> Option<File> {
        let id = self.number();
        let (answer, copy) = self.asked(&Ask::Begin { id }, Some(proof))?;
        let (Answer::Copy { ticket }, Some(mut copy)) = (answer, copy) else {
            return None;
        };
        let keep = write(&mut copy);
        let id = self.number();
        let (answer, _) = self.asked(&Ask::End { id, ticket, keep }, None)?;
        (answer == Answer::Saved(true)).then_some(copy)
    }
}

fn timespec(time: Duration) -> Timespec {
    Timespec {
        tv_sec: time.as_secs() as i64,
        tv_nsec: i64::from(time.subsec_nanos()),
    }
}

fn readable(stream: &UnixStream, wait: Duration) -> bool {
    let mut fds = [PollFd::from_borrowed_fd(stream.as_fd(), PollFlags::IN)];
    poll(&mut fds, Some(&timespec(wait))).is_ok_and(|n| n > 0)
}

/// The channel the launcher put on the standard input, if it did.
fn channel() -> Option<UnixStream> {
    if std::env::var(CHANNEL_ENV).ok()? != "0" {
        return None;
    }
    let own: OwnedFd = std::io::stdin().as_fd().try_clone_to_owned().ok()?;
    let stream = UnixStream::from(own);
    stream.peer_addr().ok()?;
    Some(stream)
}

/// The running service of the cell.
pub struct Files {
    socket: PathBuf,
    /// Closed to end the thread.
    stop: UnixStream,
    thread: JoinHandle<()>,
}

impl Files {
    /// Starts it in the runtime directory `dir`; `None`: the launcher gave no channel, or the app
    /// has no data directory – the app then runs without the chooser, as before.
    pub fn start(dir: &Path) -> Option<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        Self::with(channel()?, dir, &home)
    }

    /// The same on the channel `stream` with the app's data at `home`.
    pub fn with(stream: UnixStream, dir: &Path, home: &Path) -> Option<Self> {
        let socket = dir.join(SOCKET);
        let bus = Bus::new(&socket).ok()?;
        let copies = Copies::new(home).ok()?;
        let (stop, ended) = UnixStream::pair().ok()?;
        let line = Line {
            channel: Channel::new(stream),
            later: VecDeque::new(),
            last: 0,
            open: true,
        };
        let thread = std::thread::Builder::new()
            .name("ultar-wayland-files".into())
            .spawn(move || serve(bus, line, copies, &ended))
            .ok()?;
        Some(Self {
            socket,
            stop,
            thread,
        })
    }

    /// What tells the program about the bus and makes its toolkit use the portal.
    pub fn env(&self) -> [(&'static str, String); 4] {
        let address = format!("unix:path={}", self.socket.display());
        [
            ("DBUS_SESSION_BUS_ADDRESS", address),
            ("GTK_USE_PORTAL", "1".to_owned()),
            ("GDK_DEBUG", "portals".to_owned()),
            ("QT_QPA_PLATFORMTHEME", "xdgdesktopportal".to_owned()),
        ]
    }

    /// The program ended: what it saved goes into the person's files, then it is over.
    pub fn finish(self) {
        drop(self.stop);
        let _ = self.thread.join();
    }
}

fn wait(bus: &Bus, line: &Line, ended: &UnixStream, busy: bool) -> bool {
    let mut fds = bus.poll_fds();
    if line.open {
        let stream = line.channel.stream();
        fds.push(PollFd::from_borrowed_fd(stream.as_fd(), PollFlags::IN));
    }
    fds.push(PollFd::from_borrowed_fd(ended.as_fd(), PollFlags::IN));
    let limit = timespec(LOOK);
    let _ = poll(&mut fds, busy.then_some(&limit));
    fds.last().is_some_and(|fd| !fd.revents().is_empty())
}

fn serve(mut bus: Bus, mut line: Line, mut copies: Copies, ended: &UnixStream) {
    let mut portal = Portal::default();
    loop {
        let over = wait(&bus, &line, ended, copies.any());
        for call in bus.step() {
            if let Some(ask) = portal.call(&mut bus, &call) {
                if !line.ask(&ask, None) {
                    portal.nothing(&mut bus, ask.id(), true);
                }
            }
        }
        if over {
            return copies.finish(&mut line);
        }
        copies.save(&mut line, false);
        while let Some((id, answer, file)) = line.next() {
            match (answer, file) {
                (Answer::Chosen { name }, Some(file)) => {
                    portal.chosen(&mut bus, &mut copies, id, (&name, file));
                }
                (Answer::Cancelled, _) => portal.nothing(&mut bus, id, false),
                _ => portal.nothing(&mut bus, id, true),
            }
        }
        if !line.open {
            portal.end_all(&mut bus);
        }
        bus.flush();
    }
}
