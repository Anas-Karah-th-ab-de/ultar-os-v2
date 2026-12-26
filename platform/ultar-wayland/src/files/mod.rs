//! Files of the person for an app from another system (OFFEN-PLAN 9.6d,
//! `docs/archiv/integration/file-picker.md`).
//!
//! The launcher gives the bridge a channel ([`ultar_bus::cellfiles`]) as its standard input. The
//! bridge offers the app a session bus of its own cell ([`bus`]) with the file chooser portal
//! ([`portal`]); a choice reaches the app as a copy with a path ([`kept`]), and what the app saves
//! there goes back into the person's file. Everything runs with the app's own user: the bridge
//! can do nothing the app could not ask for itself.
//!
//! A Windows program asks through files instead of the bus ([`slips`]).
//!
//! One thread serves the bus and the channel, a second one reads and writes the files
//! ([`worker`]): a file of many gigabytes never holds the program's calls up.

pub mod bus;
pub mod kept;
pub mod portal;
mod slips;
pub mod wire;
mod worker;

use bus::Bus;
use kept::Copies;
use portal::Portal;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use slips::Slips;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;
use ultar_bus::cellfiles::{arrived, Answer, Ask, Channel, ARRIVES, CHANNEL_ENV};
use worker::{Done, Job, Question, Worker, SAVE_MARK};

/// Name of the bus socket in the runtime directory.
const SOCKET: &str = "bus";
/// How often the bridge looks for a question of a Windows program, and for a program that listens
/// to its answer at last.
const LOOK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 250_000_000,
};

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

/// The channel the launcher gave: the standard input itself, or a descriptor that comes ahead of
/// what the program reads there (`false`).
fn channel(given: &str) -> Option<(UnixStream, bool)> {
    let input = std::io::stdin();
    match given {
        "0" => {
            let own: OwnedFd = input.as_fd().try_clone_to_owned().ok()?;
            let stream = UnixStream::from(own);
            stream.peer_addr().ok()?;
            Some((stream, true))
        }
        ARRIVES => Some((arrived(input.as_fd()).ok()?, false)),
        _ => None,
    }
}

/// The running service of the cell.
pub struct Files {
    /// The channel is the standard input: the program gets none.
    pub takes_input: bool,
    socket: PathBuf,
    /// Closed to end the thread.
    stop: UnixStream,
    /// The program got a file of the person.
    given: Arc<AtomicBool>,
    /// The program was ended in the middle of its work.
    cut: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Files {
    /// Starts it in the runtime directory `dir`; `None`: the launcher gave no channel, or the app
    /// has no data directory – the app then runs without the chooser, as before. `windows`: the
    /// program is a Windows program.
    pub fn start(dir: &Path, windows: bool) -> Option<Self> {
        let given = std::env::var(CHANNEL_ENV).ok()?;
        let files = Self::on(&given, dir, windows);
        if files.is_none() {
            // the toolkit shows its own window then, with an empty folder: the log says why
            eprintln!("ultar-wayland: no file window of the system: channel {given} is not usable");
        }
        files
    }

    fn on(given: &str, dir: &Path, windows: bool) -> Option<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let (stream, takes_input) = channel(given)?;
        let files = Self::with(stream, dir, &home, windows)?;
        Some(Self {
            takes_input,
            ..files
        })
    }

    /// The same on the channel `stream` with the app's data at `home`.
    pub fn with(stream: UnixStream, dir: &Path, home: &Path, windows: bool) -> Option<Self> {
        let socket = dir.join(SOCKET);
        let bus = Bus::new(&socket).ok()?;
        let copies = Copies::new(home).ok()?;
        let slips = windows.then(|| Slips::new(copies.root()).ok()).flatten();
        let (stop, ended) = UnixStream::pair().ok()?;
        let line = Line {
            channel: Channel::new(stream),
            open: true,
            waiting: BTreeMap::new(),
        };
        let cut = copies.cut();
        let worker = Worker::start(copies).ok()?;
        let given = Arc::<AtomicBool>::default();
        let told = Arc::clone(&given);
        let thread = std::thread::Builder::new()
            .name("ultar-wayland-files".into())
            .spawn(move || serve((bus, slips), line, worker, (&ended, &told)))
            .ok()?;
        Some(Self {
            takes_input: true,
            socket,
            stop,
            given,
            cut,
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

    /// Whether the program got a file of the person.
    pub fn given(&self) -> bool {
        self.given.load(Ordering::Relaxed)
    }

    /// The program ended: what it saved goes into the person's files, then it is over. `cut`: it
    /// was ended, what it wrote last may be half a file.
    pub fn finish(self, cut: bool) {
        self.cut.store(cut, Ordering::Relaxed);
        drop(self.stop);
        let _ = self.thread.join();
    }
}

/// Waits until something is to be done, at most for `limit`; what of the last two is readable.
fn wait(
    (bus, limit): (&Bus, Option<&Timespec>),
    line: &Line,
    bell: &UnixStream,
    ended: Option<&UnixStream>,
) -> (bool, bool) {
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
    let _ = poll(&mut fds, limit);
    let there = |at: usize| fds.get(at).is_some_and(|fd| !fd.revents().is_empty());
    (there(bell_at), there(bell_at + 1))
}

/// Who asks: the portal on the bus, or a Windows program through its files.
struct Askers {
    bus: Bus,
    portal: Portal,
    slips: Option<Slips>,
}

impl Askers {
    /// The new questions for the launcher.
    fn asks(&mut self) -> Vec<Ask> {
        let calls = self.bus.step();
        let asks = calls
            .iter()
            .filter_map(|call| self.portal.call(&mut self.bus, call));
        let mut asks: Vec<Ask> = asks.collect();
        asks.extend(self.slips.iter_mut().flat_map(Slips::look));
        asks
    }

    fn slips(&mut self, id: u32) -> Option<&mut Slips> {
        self.slips.as_mut().filter(|_| id & slips::MARK != 0)
    }

    fn waits(&mut self, id: u32) -> Option<bool> {
        match self.slips(id) {
            Some(slips) => slips.waits(id),
            None => self.portal.waits(id),
        }
    }

    fn file(&mut self, id: u32, path: Option<&Path>) {
        match self.slips(id) {
            Some(slips) => slips.file(id, path),
            None => self.portal.file(&mut self.bus, id, path),
        }
    }

    fn over(&mut self, id: u32, refused: bool) {
        match self.slips(id) {
            Some(slips) => slips.over(id, refused),
            None => self.portal.over(&mut self.bus, id, refused),
        }
    }

    fn end_all(&mut self) {
        self.portal.end_all(&mut self.bus);
        self.slips.iter_mut().for_each(Slips::end_all);
    }

    /// What the worker does with the launcher's answer to a question. Ends go the same way as
    /// the files, so none comes before the last file is there.
    fn job(&mut self, (id, answer, file): Told) -> Option<Job> {
        match (answer, file) {
            // the program gave the request up: the file is closed unread
            (Answer::Chosen { name }, Some(file)) => self.waits(id).map(|new| Job::File {
                id,
                name,
                file,
                new,
            }),
            (Answer::Cancelled, _) => Some(Job::End(id, false)),
            _ => Some(Job::End(id, true)),
        }
    }
}

/// Everything between the program, the launcher and the worker, until the program ended and
/// the worker has put the last save away.
fn serve(
    (bus, slips): (Bus, Option<Slips>),
    mut line: Line,
    worker: Worker,
    (ended, given): (&UnixStream, &AtomicBool),
) {
    let (windows, mut late) = (slips.is_some(), false);
    let portal = Portal::default();
    let mut askers = Askers { bus, portal, slips };
    let (mut bell, mut jobs) = (worker.bell, Some(worker.jobs));
    loop {
        let ended = jobs.as_ref().map(|_| ended);
        let limit = (windows || late).then_some(&LOOK);
        let (rung, over) = wait((&askers.bus, limit), &line, &bell, ended);
        if over {
            // no new file is begun; the worker saves what there is, then its bell closes
            worker.stop.store(true, Ordering::Relaxed);
            jobs = None;
        }
        for ask in askers.asks() {
            if !line.ask(&ask, None) {
                askers.over(ask.id(), true);
            }
        }
        if rung && matches!(bell.read(&mut [0; 64]), Ok(0) | Err(_)) {
            return;
        }
        worker.questions.try_iter().for_each(|q| line.question(q));
        while let Some(told) = line.next() {
            if told.0 & SAVE_MARK != 0 {
                line.answered(told);
            } else if let Some(job) = askers.job(told) {
                let _ = jobs.as_ref().map(|jobs| jobs.send(job));
            }
        }
        for done in worker.done.try_iter() {
            match done {
                Done::File(id, path) => {
                    given.fetch_or(path.is_some(), Ordering::Relaxed);
                    askers.file(id, path.as_deref());
                }
                Done::End(id, refused) => askers.over(id, refused),
            }
        }
        if !line.open {
            askers.end_all();
        }
        late = askers.portal.deliver(&mut askers.bus);
        askers.bus.flush();
    }
}
