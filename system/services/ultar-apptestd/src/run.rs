//! One confirmed test: the cell asks, the gate decides, and only here connections are made. The
//! service looks each name up again for every connection, connects to the address of the permit
//! and never to the name, and passes bytes on without reading them. An application on the
//! internet gets nothing but the question for the person's code until the cell has seen it
//! there.

use crate::journal::Kept;
use crate::wire::{self, App, Ask, Found, Reach, Reply, MAX_CHUNK};
use crate::words;
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::apptest::{End, Finding, JournalLine};
use ultar_prueffreigabe::{Denied, Gate, Grant, Permit, Place, Stop};

/// How long a connection may take to come about.
const CONNECT: Duration = Duration::from_secs(3);
/// How long one connection may last in all.
const CONNECTION: Duration = Duration::from_secs(20);
/// The longest wait for bytes the cell may ask for.
const MAX_WAIT: Duration = Duration::from_secs(5);
/// Most bytes sent and read on one connection.
const MAX_SENT: usize = 64 * 1024;
/// See [`MAX_SENT`].
const MAX_READ: usize = 1024 * 1024;
/// Connections to an application on the internet before it showed the code.
const BEFORE_PROOF: u32 = 3;
/// Most findings of a test.
const MAX_FOUND: usize = 200;
/// The cell says something at least this often, or it hangs.
pub const PATIENCE: Duration = Duration::from_secs(60);
/// How often a wait looks whether the test was stopped.
const LOOK: Duration = Duration::from_millis(100);

/// What the service sees of a test while it runs.
#[derive(Debug, Default)]
pub struct Shared {
    /// Requests that went out.
    pub sent: u32,
    /// What was found.
    pub findings: Vec<Finding>,
    /// The last decisions.
    pub journal: VecDeque<JournalLine>,
}

/// A test an administrator confirmed.
pub struct Order {
    /// The approval.
    pub grant: Grant,
    /// The applications.
    pub apps: Vec<App>,
    /// The program of the cell.
    pub cell: PathBuf,
    /// Where the journal goes.
    pub journal: PathBuf,
    /// How long the cell may say nothing ([`PATIENCE`]).
    pub patience: Duration,
}

/// The addresses a name leads to now.
pub fn look_up(host: &str) -> Vec<IpAddr> {
    if let Ok(addr) = host.parse() {
        return vec![addr];
    }
    let found = (host, 0).to_socket_addrs();
    found.map_or_else(|_| Vec::new(), |all| all.map(|a| a.ip()).collect())
}

/// The connection that is open.
struct Connection {
    stream: TcpStream,
    permit: Permit,
    until: Instant,
    sent: usize,
    read: usize,
    /// Its answer led elsewhere.
    moved: bool,
}

/// What is known of one application.
struct Known {
    app: App,
    /// It may be tested: near, or it showed the code.
    open: bool,
    /// Connections before that.
    asked: u32,
}

struct Run<'a> {
    gate: Gate<Kept>,
    apps: Vec<Known>,
    connection: Option<Connection>,
    shared: Arc<Mutex<Shared>>,
    began: Instant,
    /// The gate ended the test.
    end: Option<End>,
    tell: &'a dyn Fn(),
}

/// The socket to the cell, read until a whole frame is there, the test is stopped or the cell
/// hangs.
struct Patient<'a> {
    socket: &'a UnixStream,
    stop: &'a Stop,
    until: Instant,
}

impl Read for Patient<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        loop {
            match self.socket.read(into) {
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    if self.stop.stopped() || Instant::now() >= self.until {
                        return Err(ErrorKind::TimedOut.into());
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                other => return other,
            }
        }
    }
}

impl Run<'_> {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Whether `host` may be asked at `port` before the gate looks at it: an application on the
    /// internet that did not show the code is asked for nothing else.
    fn may_ask(&mut self, host: &str, port: u16) -> bool {
        let Some(known) = self.apps.iter_mut().find(|k| k.app.host == host) else {
            // not confirmed: the gate says so and writes it down
            return true;
        };
        if known.open {
            return true;
        }
        known.asked += 1;
        port == known.app.port && known.asked <= BEFORE_PROOF
    }

    /// The permit for one request to `place`, waiting for the pace.
    fn permit(&mut self, place: &Place) -> Result<Permit, Denied> {
        loop {
            let addrs = look_up(&place.host);
            let now = self.now_ms();
            match self.gate.ask(place, &addrs, now) {
                Err(Denied::Wait(ms)) => {
                    let until = Instant::now() + Duration::from_millis(ms);
                    while Instant::now() < until && !self.gate.stop().stopped() {
                        let left = until.saturating_duration_since(Instant::now());
                        std::thread::sleep(left.min(LOOK));
                    }
                }
                decided => return decided,
            }
        }
    }

    /// What the cell hears of a no; the gate's own end is the end of the test.
    fn denied(&mut self, why: Denied) -> Reply {
        self.end = match why {
            Denied::Stopped => Some(End::Stopped),
            Denied::Over => Some(End::Over),
            Denied::UsedUp => Some(End::UsedUp),
            Denied::Journal | Denied::NoGrant => Some(End::Failed),
            _ => return Reply::Refused,
        };
        Reply::Over
    }

    fn close(&mut self) {
        if self.connection.take().is_some_and(|c| !c.moved) {
            self.gate.answered();
        }
    }

    fn open(&mut self, host: String, port: u16) -> Reply {
        self.close();
        if !self.may_ask(&host, port) {
            return Reply::Refused;
        }
        let place = Place {
            host,
            port,
            secure: false,
        };
        let permit = match self.permit(&place) {
            Ok(permit) => permit,
            Err(why) => return self.denied(why),
        };
        if let Ok(mut shared) = self.shared.lock() {
            shared.sent = self.gate.used();
        }
        (self.tell)();
        match TcpStream::connect_timeout(&permit.addr, CONNECT) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                let _ = stream.set_write_timeout(Some(MAX_WAIT));
                self.connection = Some(Connection {
                    stream,
                    permit,
                    until: Instant::now() + CONNECTION,
                    sent: 0,
                    read: 0,
                    moved: false,
                });
                Reply::Ok
            }
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => Reply::Closed,
            Err(_) => Reply::Silent,
        }
    }

    fn send(&mut self, bytes: &[u8]) -> Reply {
        let Some(c) = self.connection.as_mut() else {
            return Reply::End;
        };
        let room = c.sent + bytes.len() <= MAX_SENT && bytes.len() <= MAX_CHUNK;
        if !room || !c.permit.holds() || Instant::now() >= c.until {
            return Reply::End;
        }
        c.sent += bytes.len();
        match c.stream.write_all(bytes) {
            Ok(()) => Reply::Ok,
            Err(_) => Reply::End,
        }
    }

    fn receive(&mut self, wait_ms: u32) -> Reply {
        let Some(c) = self.connection.as_mut() else {
            return Reply::End;
        };
        let wait = Duration::from_millis(wait_ms.into()).min(MAX_WAIT);
        let until = (Instant::now() + wait).min(c.until);
        let mut into = vec![0u8; MAX_CHUNK];
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if c.read >= MAX_READ || !c.permit.holds() || Instant::now() >= c.until {
                return Reply::End;
            }
            if left.is_zero() {
                return Reply::Silent;
            }
            let _ = c.stream.set_read_timeout(Some(left.min(LOOK)));
            match c.stream.read(&mut into) {
                Ok(0) => return Reply::End,
                Ok(n) => {
                    c.read += n;
                    into.truncate(n);
                    return Reply::Bytes(into);
                }
                Err(e) => match e.kind() {
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted => {}
                    _ => return Reply::End,
                },
            }
        }
    }

    fn follow(&mut self, from: &Place, location: &str) -> Reply {
        if let Some(c) = self.connection.as_mut() {
            c.moved = true;
        }
        let now = self.now_ms();
        match self.gate.redirect(from, location, now) {
            Ok(to) => Reply::Place {
                host: to.host,
                port: to.port,
                secure: to.secure,
            },
            Err(why) => self.denied(why),
        }
    }

    /// Takes a finding of the cell, as far as it can be one.
    fn found(&mut self, found: &Found) {
        let Some(known) = self.apps.get(usize::from(found.app)) else {
            return;
        };
        let finding = words::finding(&known.app, found);
        if let Ok(mut shared) = self.shared.lock() {
            if shared.findings.len() < MAX_FOUND && !shared.findings.contains(&finding) {
                shared.findings.push(finding);
            }
        }
        (self.tell)();
    }

    /// Carries out what the cell asks for; `None`: there is nothing to answer.
    fn turn(&mut self, ask: Ask) -> Option<Reply> {
        if self.end.is_some() {
            return Some(Reply::Over);
        }
        Some(match ask {
            Ask::Open { host, port } => self.open(host, port),
            Ask::Send(bytes) => self.send(&bytes),
            Ask::Read(wait) => self.receive(wait),
            Ask::Follow {
                host,
                port,
                secure,
                location,
            } => self.follow(&Place { host, port, secure }, &location),
            Ask::Close => {
                self.close();
                return None;
            }
            Ask::Proven(app) => {
                if let Some(known) = self.apps.get_mut(usize::from(app)) {
                    known.open = true;
                }
                return None;
            }
            Ask::Found(found) => {
                self.found(&found);
                return None;
            }
            Ask::Done => return None,
        })
    }
}

/// Starts the cell: nothing in its environment, one descriptor, the socket.
fn start_cell(program: &Path) -> std::io::Result<(Child, UnixStream)> {
    let (mine, theirs) = UnixStream::pair()?;
    let child = Command::new(program)
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    mine.set_read_timeout(Some(LOOK))?;
    mine.set_write_timeout(Some(MAX_WAIT))?;
    Ok((child, mine))
}

/// The talk with the cell until one of them ends it.
fn talk(run: &mut Run<'_>, cell: &UnixStream, stop: &Stop, patience: Duration) -> End {
    let job: Vec<App> = run.apps.iter().map(|k| k.app.clone()).collect();
    let mut to = cell;
    if wire::write(&mut to, &Reply::Job(job)).is_err() {
        return End::Failed;
    }
    loop {
        let mut from = Patient {
            socket: cell,
            stop,
            until: Instant::now() + patience,
        };
        let ask = match wire::read::<Ask>(&mut from) {
            Ok(Ask::Done) => return run.end.unwrap_or(End::Done),
            Ok(ask) => ask,
            Err(_) if stop.stopped() => return End::Stopped,
            Err(_) => return run.end.unwrap_or(End::Failed),
        };
        if let Some(reply) = run.turn(ask) {
            let over = reply == Reply::Over;
            if wire::write(&mut to, &reply).is_err() || over {
                return run.end.unwrap_or(End::Failed);
            }
        }
    }
}

/// The gate of `order`, with its journal; from its [`Gate::stop`] the test is stopped.
pub fn gate(order: &Order, shared: &Arc<Mutex<Shared>>) -> std::io::Result<Gate<Kept>> {
    let journal = Kept::create(&order.journal, shared.clone())?;
    Ok(Gate::open(order.grant.clone(), journal, 0))
}

/// Runs the test to its end. `tell` is called after every change of `shared`.
pub fn conduct(
    order: Order,
    gate: Gate<Kept>,
    shared: &Arc<Mutex<Shared>>,
    tell: &dyn Fn(),
) -> End {
    let known = |app: App| Known {
        open: app.reach != Reach::Internet,
        app,
        asked: 0,
    };
    let stop = gate.stop();
    let mut run = Run {
        gate,
        apps: order.apps.into_iter().map(known).collect(),
        connection: None,
        shared: shared.clone(),
        began: Instant::now(),
        end: None,
        tell,
    };
    let Ok((mut child, cell)) = start_cell(&order.cell) else {
        return End::Failed;
    };
    let end = talk(&mut run, &cell, &stop, order.patience);
    let _ = child.kill();
    let _ = child.wait();
    let now = run.now_ms();
    run.gate.end(now);
    end
}
