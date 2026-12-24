//! The sign-in at a cable (802.1X, OFFEN-PLAN 8.5): a switch that wants to know who is there lets
//! nothing through but these frames until it does. [`Cable`] is one interface's side of it (no
//! sockets, time given in ms), [`CableSide`] runs all of them on a thread of its own – only while a
//! sign-in is set.
//!
//! A cable without such a switch is not held up: the device asks three times, nobody answers, and
//! DHCP has gone on in the meantime. A refused sign-in is not tried again at once: a wrong password
//! repeated every minute locks the account.

use crate::sign_in::{eap_of, Attempt, Helper, Went, START_FRAME};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use ultar_bus::messages::net::{SignIn, SignInPhase, SignInProblem, WiredSignIn};
use ultar_hal_netlink::eapol::EapolSocket;

/// Pause between two "begin" frames, and how many go out.
const START_EVERY_MS: u64 = 5_000;
const STARTS: u8 = 3;
/// The server has this long to go on.
const SILENT_MS: u64 = 30_000;
/// Rest after a refused sign-in; it doubles up to [`REST_MAX_MS`].
const REST_FIRST_MS: u64 = 60_000;
const REST_MAX_MS: u64 = 1_800_000;

/// One interface's sign-in.
#[derive(Default)]
pub struct Cable {
    phase: SignInPhase,
    problem: Option<SignInProblem>,
    attempt: Attempt,
    /// When something is due: the next "begin", the end of the patience or of the rest.
    due: Option<u64>,
    starts: u8,
    rest: u64,
}

/// What a step asks the caller to do.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Do {
    /// Send this EAPOL frame.
    pub send: Option<Vec<u8>>,
    /// The switch lets this device in now: ask for an address at once.
    pub renew: bool,
}

impl Cable {
    /// Where it is, and why it failed.
    pub fn state(&self) -> (SignInPhase, Option<SignInProblem>) {
        (self.phase, self.problem)
    }

    /// The cable was plugged in, pulled, or the sign-in changed.
    pub fn link(&mut self, up: bool, h: &mut dyn Helper, now: u64) {
        self.attempt.end(h);
        *self = Cable {
            phase: SignInPhase::Waiting,
            due: up.then_some(now),
            ..Cable::default()
        };
    }

    /// When [`Cable::tick`] has something to do.
    pub fn deadline(&self) -> Option<u64> {
        self.due
    }

    /// Timers.
    pub fn tick(&mut self, h: &mut dyn Helper, now: u64) -> Do {
        if self.due.is_none_or(|t| now < t) {
            return Do::default();
        }
        if matches!(self.phase, SignInPhase::Working | SignInPhase::Failed) {
            // the server fell silent, or the rest is over: from the beginning
            self.attempt.end(h);
            self.starts = 0;
        }
        if self.phase != SignInPhase::Done {
            self.phase = SignInPhase::Waiting;
        }
        if self.starts >= STARTS {
            self.due = None; // nobody here asks; a frame of the switch still begins it
            return Do::default();
        }
        self.starts += 1;
        self.due = Some(now + START_EVERY_MS);
        Do {
            send: Some(START_FRAME.to_vec()),
            ..Do::default()
        }
    }

    /// An EAPOL frame of the switch.
    pub fn frame(&mut self, f: &[u8], s: &SignIn, h: &mut dyn Helper, now: u64) -> Do {
        let resting = self.phase == SignInPhase::Failed && self.due.is_some_and(|t| now < t);
        let Some(packet) = eap_of(f).filter(|_| !resting) else {
            return Do::default();
        };
        // a success or failure out of nothing begins no sign-in
        if !self.attempt.runs() && packet.first() != Some(&1) {
            return Do::default();
        }
        let again = self.phase == SignInPhase::Done;
        match self.attempt.packet(h, s, packet) {
            Went::On(send) => {
                if !again {
                    self.phase = SignInPhase::Working;
                }
                self.due = Some(now + SILENT_MS);
                Do {
                    send,
                    ..Do::default()
                }
            }
            Went::Done(_) => {
                *self = Cable {
                    phase: SignInPhase::Done,
                    ..Cable::default()
                };
                Do {
                    renew: !again,
                    ..Do::default()
                }
            }
            Went::Failed(p, send) => {
                self.phase = SignInPhase::Failed;
                self.problem = Some(p);
                self.rest = (self.rest * 2).clamp(REST_FIRST_MS, REST_MAX_MS);
                self.due = Some(now + self.rest);
                Do {
                    send,
                    ..Do::default()
                }
            }
        }
    }
}

/// A wired interface as the thread needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    /// Its name.
    pub name: String,
    /// Its number.
    pub index: u32,
    /// The card's address.
    pub mac: [u8; 6],
}

/// Hears what changed: the state for the bus, and an interface that is let in now.
pub type OnCable = Box<dyn Fn(WiredSignIn, Option<String>) + Send>;

enum Command {
    /// The wired interfaces with a link.
    Wires(Vec<Wire>),
    /// The sign-in changed (`None`: end).
    SignIn(Option<Box<SignIn>>),
}

/// The service's side of the thread.
#[derive(Default)]
pub struct CableSide {
    thread: Option<(Sender<Command>, UnixStream)>,
    wires: Vec<Wire>,
}

impl CableSide {
    /// A sign-in was set or taken away: the thread starts, goes on with it, or ends.
    pub fn sign_in(&mut self, s: Option<SignIn>, helper: Box<dyn Helper>, news: OnCable) {
        if let Some(s) = s {
            if self.thread.is_none() {
                self.thread = start(Box::new(s), helper, news);
            } else {
                self.send(Command::SignIn(Some(Box::new(s))));
            }
            self.send(Command::Wires(self.wires.clone()));
        } else {
            self.send(Command::SignIn(None));
            self.thread = None;
        }
    }

    /// The wired interfaces with a link, as the kernel shows them now.
    pub fn wires(&mut self, now: Vec<Wire>) {
        if now != self.wires {
            self.wires.clone_from(&now);
            self.send(Command::Wires(now));
        }
    }

    fn send(&mut self, c: Command) {
        if let Some((tx, wake)) = &mut self.thread {
            if tx.send(c).is_ok() {
                let _ = wake.write(&[1]);
            }
        }
    }
}

fn start(s: Box<SignIn>, h: Box<dyn Helper>, n: OnCable) -> Option<(Sender<Command>, UnixStream)> {
    let (tx, rx) = channel();
    let (ours, theirs) = UnixStream::pair().ok()?;
    ours.set_nonblocking(true).ok()?;
    theirs.set_nonblocking(true).ok()?;
    std::thread::Builder::new()
        .name("cable".into())
        .stack_size(256 * 1024)
        .spawn(move || run(s, h, &rx, theirs, &n))
        .ok()?;
    Some((tx, ours))
}

/// An interface with its socket.
struct Port {
    wire: Wire,
    socket: EapolSocket,
    cable: Cable,
}

fn wait(ports: &[Port], wake: &UnixStream, ms: u64) {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    let timeout = Timespec {
        tv_sec: (ms / 1000) as i64,
        tv_nsec: ((ms % 1000) * 1_000_000) as i64,
    };
    let mut fds = vec![PollFd::new(wake, PollFlags::IN)];
    fds.extend(ports.iter().map(|p| PollFd::new(&p.socket, PollFlags::IN)));
    let _ = poll(&mut fds, Some(&timeout));
}

/// The state for the bus: of the interface where most is going on.
fn state(ports: &[Port], s: &SignIn) -> WiredSignIn {
    let weight = |p: &&Port| match p.cable.state().0 {
        SignInPhase::Off => 0,
        SignInPhase::Waiting => 1,
        SignInPhase::Done => 2,
        SignInPhase::Failed => 3,
        SignInPhase::Working => 4,
    };
    let most = ports.iter().max_by_key(weight);
    let (phase, problem) = most.map_or((SignInPhase::Waiting, None), |p| p.cable.state());
    let asked = most.filter(|_| phase != SignInPhase::Waiting);
    WiredSignIn {
        phase,
        problem,
        interface: asked.map(|p| p.wire.name.clone()),
        identity: Some(s.identity.clone()),
        method: Some(s.method),
    }
}

/// The sockets for `wires`: those that stay keep theirs, new ones begin.
fn plug(ports: &mut Vec<Port>, wires: Vec<Wire>, h: &mut dyn Helper, now: u64) {
    ports.retain_mut(|p| {
        let stays = wires.contains(&p.wire);
        if !stays {
            p.cable.link(false, h, now);
        }
        stays
    });
    for wire in wires {
        if ports.iter().any(|p| p.wire == wire) {
            continue;
        }
        if let Ok(socket) = EapolSocket::open(wire.index) {
            let mut cable = Cable::default();
            cable.link(true, h, now);
            ports.push(Port {
                wire,
                socket,
                cable,
            });
        }
    }
}

/// Takes the frames of one interface and its timers; `true`: it is let in now.
fn serve(p: &mut Port, s: &SignIn, h: &mut dyn Helper, now: u64) -> bool {
    let mut renew = false;
    for _ in 0..16 {
        let Ok(Some(f)) = p.socket.recv(p.wire.mac) else {
            break;
        };
        let todo = p.cable.frame(&f, s, h, now);
        renew |= todo.renew;
        if let Some(f) = todo.send {
            let _ = p.socket.send(p.wire.mac, &f);
        }
    }
    if let Some(f) = p.cable.tick(h, now).send {
        let _ = p.socket.send(p.wire.mac, &f);
    }
    renew
}

fn run(
    mut sign_in: Box<SignIn>,
    mut helper: Box<dyn Helper>,
    rx: &Receiver<Command>,
    mut wake: UnixStream,
    news: &OnCable,
) {
    let started = Instant::now();
    let now = || started.elapsed().as_millis() as u64;
    let (mut ports, mut last) = (Vec::<Port>::new(), None);
    loop {
        let due = ports.iter().filter_map(|p| p.cable.deadline()).min();
        let ms = due.map_or(60_000, |d| d.saturating_sub(now()).min(60_000));
        wait(&ports, &wake, ms);
        let mut buf = [0u8; 64];
        while matches!(wake.read(&mut buf), Ok(n) if n > 0) {}
        for c in rx.try_iter() {
            match c {
                Command::Wires(w) => plug(&mut ports, w, helper.as_mut(), now()),
                Command::SignIn(Some(s)) => {
                    sign_in = s;
                    for p in &mut ports {
                        p.cable.link(true, helper.as_mut(), now());
                    }
                }
                Command::SignIn(None) => return,
            }
        }
        let mut renew = None;
        for p in &mut ports {
            if serve(p, &sign_in, helper.as_mut(), now()) {
                renew = Some(p.wire.name.clone());
            }
        }
        let state = state(&ports, &sign_in);
        if renew.is_some() || last.as_ref() != Some(&state) {
            news(state.clone(), renew);
            last = Some(state);
        }
    }
}

#[cfg(test)]
#[path = "cable_tests.rs"]
mod tests;
