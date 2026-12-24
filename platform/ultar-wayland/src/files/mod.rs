//! Files of the person for an app from another system (OFFEN-PLAN 9.6d,
//! `docs/integration/file-picker.md`).
//!
//! The launcher gives the bridge a channel ([`ultar_bus::cellfiles`]) as its standard input. The
//! bridge offers the app a session bus of its own cell ([`bus`]) with the file chooser portal
//! ([`portal`]); a choice reaches the app as a copy with a path ([`kept`]), and what the app saves
//! there goes back into the person's file. Everything runs with the app's own user: the bridge
//! can do nothing the app could not ask for itself.
//!
//! One thread serves the bus and the channel, a second one reads and writes the files
//! ([`worker`]): a file of many gigabytes never holds the program's calls up.

pub mod bus;
pub mod kept;
pub mod portal;
pub mod wire;
mod worker;

use bus::Bus;
use kept::Copies;
use portal::Portal;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;
use ultar_bus::cellfiles::{Answer, Ask, Channel, CHANNEL_ENV};
use worker::{Done, Job, Question, Worker, SAVE_MARK};

/// Name of the bus socket in the runtime directory.
const SOCKET: &str = "bus";

type Told = (u32, Answer, Option<File>);

/// The channel to the launcher.
struct Line {
    channel: Channel,
    open: bool,
    /// Who waits for the answer to a question about a save.
    waiting: BTreeMap<u32, Sender<(Answer, Option<File>)>>,
}

impl Line {
    /// The next answer that is there.
    fn next(&mut self) -> Option<Told> {
        while self.open && readable(self.channel.stream()) {
            match self.channel.next_answer() {
                Ok(Some((id, answer, fd))) => return Some((id, answer, fd.map(File::from))),
                Ok(None) => {}
                Err(_) => {
                    self.open = false;
                    self.waiting.clear();
                }
            }
        }
        None
    }

    fn ask(&mut self, ask: &Ask, file: Option<&File>) -> bool {
        self.open = self.open && self.channel.ask(ask, file.map(AsFd::as_fd)).is_ok();
        self.open
    }

    /// Asks for the worker.
    fn question(&mut self, question: Question) {
        if self.ask(&question.ask, question.file.as_ref()) {
            self.waiting.insert(question.ask.id(), question.answer);
        }
    }

    /// An answer about a save. The worker may have given it up: the launcher's copy then goes.
    fn answered(&mut self, (id, answer, file): Told) {
        let copy = match &answer {
            Answer::Copy { ticket } => Some(*ticket),
            _ => None,
        };
        let waiting = self.waiting.remove(&id);
        let heard = waiting.is_some_and(|w| w.send((answer, file)).is_ok());
        if let (false, Some(ticket)) = (heard, copy) {
            let keep = false;
            self.ask(&Ask::End { id, ticket, keep }, None);
        }
    }
}

fn readable(stream: &UnixStream) -> bool {
    let mut fds = [PollFd::from_borrowed_fd(stream.as_fd(), PollFlags::IN)];
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&now)).is_ok_and(|n| n > 0)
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
            open: true,
            waiting: BTreeMap::new(),
        };
        let worker = Worker::start(copies).ok()?;
        let thread = std::thread::Builder::new()
            .name("ultar-wayland-files".into())
            .spawn(move || serve(bus, line, worker, &ended))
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

/// Waits until something is to be done; what of the last two is readable.
fn wait(bus: &Bus, line: &Line, bell: &UnixStream, ended: Option<&UnixStream>) -> (bool, bool) {
    let mut fds = bus.poll_fds();
    if line.open {
        let stream = line.channel.stream();
        fds.push(PollFd::from_borrowed_fd(stream.as_fd(), PollFlags::IN));
    }
    fds.push(PollFd::from_borrowed_fd(bell.as_fd(), PollFlags::IN));
    let bell_at = fds.len() - 1;
    if let Some(ended) = ended {
        fds.push(PollFd::from_borrowed_fd(ended.as_fd(), PollFlags::IN));
    }
    let _ = poll(&mut fds, None);
    let there = |at: usize| fds.get(at).is_some_and(|fd| !fd.revents().is_empty());
    (there(bell_at), there(bell_at + 1))
}

/// Everything between the program, the launcher and the worker, until the program ended and
/// the worker has put the last save away.
fn serve(mut bus: Bus, mut line: Line, worker: Worker, ended: &UnixStream) {
    let mut portal = Portal::default();
    let (mut bell, mut jobs) = (worker.bell, Some(worker.jobs));
    loop {
        let (rung, over) = wait(&bus, &line, &bell, jobs.as_ref().map(|_| ended));
        if over {
            // no new file is begun; the worker saves what there is, then its bell closes
            worker.stop.store(true, Ordering::Relaxed);
            jobs = None;
        }
        for call in bus.step() {
            if let Some(ask) = portal.call(&mut bus, &call) {
                if !line.ask(&ask, None) {
                    portal.over(&mut bus, ask.id(), true);
                }
            }
        }
        if rung && matches!(bell.read(&mut [0; 64]), Ok(0) | Err(_)) {
            return;
        }
        worker.questions.try_iter().for_each(|q| line.question(q));
        while let Some(told) = line.next() {
            if told.0 & SAVE_MARK != 0 {
                line.answered(told);
            } else if let Some(job) = job(&portal, told) {
                let _ = jobs.as_ref().map(|jobs| jobs.send(job));
            }
        }
        for done in worker.done.try_iter() {
            match done {
                Done::File(id, path) => portal.file(&mut bus, id, path.as_deref()),
                Done::End(id, refused) => portal.over(&mut bus, id, refused),
            }
        }
        if !line.open {
            portal.end_all(&mut bus);
        }
        bus.flush();
    }
}

/// What the worker does with the launcher's answer to a question of the portal. Ends go the
/// same way as the files, so none comes before the last file is there.
fn job(portal: &Portal, (id, answer, file): Told) -> Option<Job> {
    match (answer, file) {
        // the program gave the request up: the file is closed unread
        (Answer::Chosen { name }, Some(file)) => portal.waits(id).map(|new| Job::File {
            id,
            name,
            file,
            new,
        }),
        (Answer::Cancelled, _) => Some(Job::End(id, false)),
        _ => Some(Job::End(id, true)),
    }
}
