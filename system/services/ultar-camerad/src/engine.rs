//! The stream socket: who is on the other end, and the camera while somebody allowed
//! watches. Runs on a thread of its own ([`run`]); the bus side hands it the list of the
//! allowed apps through [`Shared`].

use crate::proto::{self, Ask, Mode, Status, HEAD};
use crate::source::{Count, Opener, Source, Taken};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_service::peercred::peer_credentials;
use ultar_service::socket::bind_listener;

/// Most connections at once.
pub const MAX_CONNS: usize = 8;
/// Most connections of one user id.
pub const MAX_PER_USER: usize = 2;
/// How long a connection may take to say hello.
pub const HELLO_WAIT: Duration = Duration::from_secs(2);
/// How long a connection waits for the fresh list of the allowed apps before it is refused.
pub const LIST_WAIT: Duration = Duration::from_secs(5);
/// How long the last bytes of a refused or ended connection may take to leave.
const CLOSE_WAIT: Duration = Duration::from_secs(1);
/// Most reads of the camera in one step (the newest picture counts).
const MAX_TAKES: usize = 4;
/// How often the cameras are counted while somebody watches who asked for their number.
pub const COUNT_EVERY: Duration = Duration::from_secs(1);

/// What the bus side and the socket side share.
#[derive(Default)]
pub struct Shared {
    /// The allowed apps: user id and launcher id.
    allowed: Mutex<Vec<(u32, String)>>,
    /// System services allowed for good (`--allow-service`: a video call), by user id.
    services: Vec<(u32, String)>,
    /// Whether the newest question for the list was answered (no answer: nobody new).
    fresh: AtomicBool,
    /// How often a fresh list was asked for.
    asked: AtomicU64,
    /// The value of `asked` the newest answer covers.
    answered: AtomicU64,
    /// Open connections.
    conns: AtomicUsize,
    /// The service ends.
    stop: AtomicBool,
}

impl Shared {
    fn list(&self) -> std::sync::MutexGuard<'_, Vec<(u32, String)>> {
        self.allowed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Shared state with the system services `services` allowed for good.
    pub fn with_services(services: Vec<(u32, String)>) -> Shared {
        Shared {
            services,
            ..Shared::default()
        }
    }

    /// The system service that runs as `uid`, if it is allowed for good.
    fn service_of(&self, uid: u32) -> Option<String> {
        let found = self.services.iter().find(|(u, _)| *u == uid);
        found.map(|(_, name)| name.clone())
    }

    /// Asks for a fresh list; the number an answer must cover.
    pub fn ask(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// How often a fresh list was asked for so far.
    pub fn asked(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }

    /// Whether somebody still waits for a fresh list.
    pub fn waiting(&self) -> bool {
        self.answered.load(Ordering::SeqCst) < self.asked()
    }

    /// The list arrived: `allowed` answers every question up to number `upto`.
    pub fn answer(&self, allowed: Vec<(u32, String)>, upto: u64) {
        *self.list() = allowed;
        self.fresh.store(true, Ordering::SeqCst);
        self.answered.fetch_max(upto, Ordering::SeqCst);
    }

    /// No list arrived for the questions up to `upto`: nobody new is let in. Who watches
    /// already keeps watching until [`Shared::forget`].
    pub fn no_answer(&self, upto: u64) {
        self.fresh.store(false, Ordering::SeqCst);
        self.answered.fetch_max(upto, Ordering::SeqCst);
    }

    /// Nobody is allowed any more (the list is too old to go on with).
    pub fn forget(&self) {
        self.list().clear();
        self.fresh.store(false, Ordering::SeqCst);
    }

    /// The allowed app (or system service) that runs as `uid`.
    pub fn app_of(&self, uid: u32) -> Option<String> {
        if let Some(service) = self.service_of(uid) {
            return Some(service);
        }
        let list = self.list();
        list.iter().find(|(u, _)| *u == uid).map(|(_, a)| a.clone())
    }

    /// Open connections.
    pub fn conns(&self) -> usize {
        self.conns.load(Ordering::SeqCst)
    }

    /// Ends [`run`].
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// What happened at the socket (for the log).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// An allowed app gets pictures.
    Started {
        /// Its launcher id.
        app: String,
        /// The size it asked for.
        mode: Mode,
        /// Which camera (0: the first).
        camera: u8,
    },
    /// A stream ended (`Ok`: the app closed it).
    Ended {
        /// Its launcher id.
        app: String,
        /// Why.
        why: Status,
    },
    /// A connection got no pictures.
    Refused {
        /// Its user id.
        uid: u32,
        /// Why.
        why: Status,
    },
}

enum Phase {
    /// The hello is being read.
    Hello(Vec<u8>),
    /// Asked for `want`; waiting for the list that answers question `question`.
    Listed { want: Ask, question: u64 },
    /// Gets pictures.
    Streaming,
    /// The last bytes are leaving.
    Closing,
}

struct Conn {
    sock: UnixStream,
    uid: u32,
    app: String,
    phase: Phase,
    since: Instant,
    out: Vec<u8>,
    sent: usize,
    gone: bool,
    /// The number of cameras it was told last (`None`: it did not ask for it).
    told: Option<u8>,
}

/// The camera that is open.
struct Open {
    mode: Mode,
    /// Which one (0: the first).
    which: u8,
    source: Box<dyn Source>,
}

impl Conn {
    fn streams(&self) -> bool {
        matches!(self.phase, Phase::Streaming)
    }

    fn queue(&mut self, bytes: &[u8]) {
        if self.sent == self.out.len() {
            self.out.clear();
            self.sent = 0;
        }
        self.out.extend_from_slice(bytes);
    }

    fn idle(&self) -> bool {
        self.sent == self.out.len()
    }

    fn close(&mut self, now: Instant) {
        self.phase = Phase::Closing;
        self.since = now;
    }

    /// Writes what is queued, as far as the socket takes it now (a whole picture in one
    /// step when the reader keeps up: no picture waits for the next round).
    fn flush(&mut self) {
        while self.sent < self.out.len() && !self.gone {
            match self.sock.write(&self.out[self.sent..]) {
                Ok(0) => self.gone = true,
                Ok(n) => self.sent += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => self.gone = true,
            }
        }
    }

    /// Reads up to `want` bytes into `into`; `false`: the app closed or the socket failed.
    fn read(&mut self, into: &mut Vec<u8>, want: usize) -> bool {
        let mut buf = [0u8; HEAD];
        match self.sock.read(&mut buf[..want.min(HEAD)]) {
            Ok(0) => false,
            Ok(n) => {
                into.extend_from_slice(&buf[..n]);
                true
            }
            Err(e) => matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
        }
    }
}

/// The socket side of the service.
pub struct Engine {
    listeners: Vec<UnixListener>,
    conns: Vec<Conn>,
    camera: Option<Open>,
    opener: Opener,
    count: Count,
    counted: Option<Instant>,
    shared: Arc<Shared>,
    events: Vec<Event>,
}

impl Engine {
    /// Binds the socket `path` (everybody may connect: who gets pictures is decided by
    /// the kernel's word about the peer, not by the file); the camera is opened with
    /// `opener` when it is needed.
    pub fn new(path: &Path, opener: Opener, shared: Arc<Shared>) -> io::Result<Engine> {
        let listener = bind_listener(path, Some(0o666)).map_err(io::Error::other)?;
        listener.set_nonblocking(true)?;
        Ok(Engine {
            listeners: vec![listener],
            conns: Vec::new(),
            camera: None,
            opener,
            count: Box::new(|| 1),
            counted: None,
            shared,
            events: Vec::new(),
        })
    }

    /// With `count` as the number of cameras (otherwise readers that ask are told of one).
    pub fn counting(mut self, count: Count) -> Engine {
        self.count = count;
        self
    }

    /// Serves the same pictures on a second socket `path` (the system's own apps have a
    /// directory of their own, apart from the one bound into the cells of other systems'
    /// apps); who gets pictures is decided the same way.
    pub fn listen(&mut self, path: &Path) -> io::Result<()> {
        let listener = bind_listener(path, Some(0o666)).map_err(io::Error::other)?;
        listener.set_nonblocking(true)?;
        self.listeners.push(listener);
        Ok(())
    }

    /// Whether the camera is open right now.
    pub fn camera_open(&self) -> bool {
        self.camera.is_some()
    }

    /// What happened since the last call.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// How long the loop may sleep before the next step.
    pub fn pace(&self) -> Duration {
        if self.conns.is_empty() {
            Duration::from_millis(100)
        } else if self.camera.is_some() {
            Duration::from_millis(5)
        } else {
            Duration::from_millis(10)
        }
    }

    fn accept(&mut self, now: Instant) {
        let waiting: Vec<UnixStream> = self
            .listeners
            .iter()
            .flat_map(|l| std::iter::from_fn(move || l.accept().ok().map(|(s, _)| s)))
            .collect();
        for sock in waiting {
            // who is on the other end is what the kernel recorded at connect; a kernel
            // that does not say is nobody (fail closed)
            let Some(uid) = peer_credentials(&sock).ok().map(|c| c.uid) else {
                continue;
            };
            let same = self.conns.iter().filter(|c| c.uid == uid).count();
            let full = self.conns.len() >= MAX_CONNS || same >= MAX_PER_USER;
            if full || sock.set_nonblocking(true).is_err() {
                continue;
            }
            self.conns.push(Conn {
                sock,
                uid,
                app: String::new(),
                phase: Phase::Hello(Vec::new()),
                since: now,
                out: Vec::new(),
                sent: 0,
                gone: false,
                told: None,
            });
        }
    }

    fn refuse(&mut self, at: usize, why: Status, now: Instant) {
        let c = &mut self.conns[at];
        c.queue(&proto::answer(why, c.told.unwrap_or(0)));
        c.close(now);
        self.events.push(Event::Refused { uid: c.uid, why });
    }

    /// Ends the stream of connection `at` (`Ok`: the app closed it itself).
    fn end(&mut self, at: usize, why: Status, now: Instant) {
        let c = &mut self.conns[at];
        if why == Status::Ok {
            c.gone = true;
        } else {
            c.queue(&proto::end(why));
        }
        c.close(now);
        let app = c.app.clone();
        self.events.push(Event::Ended { app, why });
    }

    /// The hello of connection `at`: read, and the fresh list asked for.
    fn hello(&mut self, at: usize, now: Instant) {
        let c = &mut self.conns[at];
        let Phase::Hello(got) = &mut c.phase else {
            return;
        };
        let mut got = std::mem::take(got);
        let want = HEAD - got.len();
        let open = c.read(&mut got, want);
        if !open || now.duration_since(c.since) >= HELLO_WAIT {
            c.gone = true;
            return;
        }
        let Ok(bytes) = <[u8; HEAD]>::try_from(got.as_slice()) else {
            c.phase = Phase::Hello(got);
            return;
        };
        match proto::parse_hello(&bytes) {
            Some(want) => {
                // the person may have answered a moment ago: never decided on an old list
                let question = self.shared.ask();
                c.phase = Phase::Listed { want, question };
                c.told = want.count.then(|| (self.count)());
                c.since = now;
            }
            // not the protocol: no answer
            None => c.gone = true,
        }
    }

    /// Decides connection `at` once the list that answers its question is there.
    fn admit(&mut self, at: usize, now: Instant) {
        let c = &self.conns[at];
        let Phase::Listed { want, question } = c.phase else {
            return;
        };
        let service = self.shared.service_of(c.uid);
        if service.is_none() && self.shared.answered.load(Ordering::SeqCst) < question {
            if now.duration_since(c.since) >= LIST_WAIT {
                self.refuse(at, Status::Denied, now);
            }
            return;
        }
        let app = self.shared.app_of(c.uid);
        let fresh = service.is_some() || self.shared.fresh.load(Ordering::SeqCst);
        let Some(app) = app.filter(|_| fresh) else {
            return self.refuse(at, Status::Denied, now);
        };
        let before = match self.camera_for(at, want, now) {
            Ok(before) => before,
            Err(why) => return self.refuse(at, why, now),
        };
        let c = &mut self.conns[at];
        c.queue(&proto::answer(Status::Ok, c.told.unwrap_or(0)));
        c.phase = Phase::Streaming;
        c.app.clone_from(&app);
        let (mode, camera) = (want.mode, want.camera);
        self.events.push(Event::Started { app, mode, camera });
        // its streams of the other camera end after the new one began: the app watches without a
        // gap, and what the person allowed "this time" goes on
        for old in before {
            self.end(old, Status::Ok, now);
        }
    }

    /// Opens the camera `want` names, or finds it open; what is to end once the stream of `at`
    /// began: the streams of another camera. There is one camera and one size at a time – only
    /// the app that watches alone may turn to another camera.
    fn camera_for(&mut self, at: usize, want: Ask, now: Instant) -> Result<Vec<usize>, Status> {
        let open = match &self.camera {
            Some(open) => (open.mode, open.which),
            None => return self.open(want.mode, want.camera).map(|()| Vec::new()),
        };
        if open == (want.mode, want.camera) {
            return Ok(Vec::new());
        }
        let streams = (0..self.conns.len()).filter(|i| self.conns[*i].streams());
        let old: Vec<usize> = streams.collect();
        let uid = self.conns[at].uid;
        let alone = old.iter().all(|i| self.conns[*i].uid == uid);
        if open.1 == want.camera || !alone {
            return Err(Status::Busy);
        }
        // the open one stops first: the bus may not carry two at once
        self.camera = None;
        let Err(why) = self.open(want.mode, want.camera) else {
            return Ok(old);
        };
        // the other one does not open: the first goes on
        if let Err(lost) = self.open(open.0, open.1) {
            old.iter().for_each(|i| self.end(*i, lost, now));
        }
        Err(why)
    }

    fn open(&mut self, mode: Mode, which: u8) -> Result<(), Status> {
        let source = (self.opener)(mode, which).map_err(|fault| fault.status())?;
        self.camera = Some(Open {
            mode,
            which,
            source,
        });
        Ok(())
    }

    /// A camera was plugged in or out: told to the readers that asked for the number.
    fn count_cameras(&mut self, now: Instant) {
        let asks = |c: &Conn| c.streams() && c.told.is_some();
        let last = self.counted.map(|at| now.duration_since(at));
        if last.is_some_and(|age| age < COUNT_EVERY) || !self.conns.iter().any(asks) {
            return;
        }
        self.counted = Some(now);
        let there = (self.count)();
        for c in self.conns.iter_mut().filter(|c| asks(c)) {
            if c.told != Some(there) {
                c.told = Some(there);
                c.queue(&proto::cameras(there));
            }
        }
    }

    /// A streaming connection: ended when the person took the camera back or the app left.
    fn watch(&mut self, at: usize, now: Instant) {
        let c = &mut self.conns[at];
        if !c.streams() {
            return;
        }
        let mut said = Vec::new();
        let open = c.read(&mut said, 1);
        let allowed = self.shared.app_of(c.uid).is_some();
        if !allowed {
            self.end(at, Status::Denied, now);
        } else if !open || !said.is_empty() || c.gone {
            // closed by the app; an app that speaks after its hello is not served either
            self.end(at, Status::Ok, now);
        }
    }

    /// Nobody watches: the camera is off.
    fn free_camera(&mut self) {
        if !self.conns.iter().any(Conn::streams) {
            self.camera = None;
        }
    }

    /// The camera's newest picture to everybody who is ready for one.
    fn pictures(&mut self, now: Instant) {
        let Some(camera) = self.camera.as_mut() else {
            return;
        };
        let mut newest = None;
        for _ in 0..MAX_TAKES {
            match camera.source.take() {
                Taken::Picture(p) => newest = Some(p),
                Taken::Nothing => break,
                Taken::Gone => {
                    self.camera = None;
                    for at in 0..self.conns.len() {
                        if self.conns[at].streams() {
                            self.end(at, Status::NoCamera, now);
                        }
                    }
                    return;
                }
            }
        }
        let Some((head, picture)) = newest.and_then(|p| Some((proto::frame_head(p.len())?, p)))
        else {
            return;
        };
        // a reader that is behind loses this picture, never a part of one
        for c in self.conns.iter_mut().filter(|c| c.streams() && c.idle()) {
            c.queue(&head);
            c.queue(&picture);
        }
    }

    /// One round: new connections, hellos, decisions, pictures, endings.
    pub fn step(&mut self, now: Instant) {
        self.accept(now);
        // who left or lost the camera first: the camera they held is free for the others
        for at in 0..self.conns.len() {
            self.watch(at, now);
        }
        self.free_camera();
        for at in 0..self.conns.len() {
            self.hello(at, now);
            self.admit(at, now);
        }
        self.pictures(now);
        self.count_cameras(now);
        for c in &mut self.conns {
            c.flush();
        }
        self.conns.retain(|c| {
            let closing = matches!(c.phase, Phase::Closing);
            let done = closing && (c.idle() || now.duration_since(c.since) >= CLOSE_WAIT);
            !(c.gone || done)
        });
        self.free_camera();
        self.shared.conns.store(self.conns.len(), Ordering::SeqCst);
    }
}

/// Runs `engine` until [`Shared::stop`] or until `post` (which hands the events to the
/// bus side) says that nobody listens any more.
pub fn run(mut engine: Engine, mut post: impl FnMut(Event) -> bool) {
    while !engine.shared.stop.load(Ordering::SeqCst) {
        engine.step(Instant::now());
        for event in engine.drain_events() {
            if !post(event) {
                return;
            }
        }
        std::thread::sleep(engine.pace());
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
