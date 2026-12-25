//! The device's name service (OFFEN-PLAN 8.2b, N5): with several networks one name server does not
//! know every name – the company's is asked for the company's names, the VPN's for those behind it,
//! the network that carries the internet for the rest; an app that is held to certain networks asks
//! there and nowhere else.
//!
//! It runs only while such a rule matters ([`Plan::needed`]); otherwise programs ask the network's
//! servers themselves, as before. The kernel lets every program with a way out reach it at
//! `127.0.0.53` and writes who asks into the sender's address (`kernel: socket/names.rs`).
//!
//! A second one serves the guests of a hotspot ([`NameService::for_guests`], [`crate::hotspot`]):
//! at the device's address among them, as long as there are any.
//!
//! It reads the name of a question ([`ultar_netproto::names`]) and passes both ways on unchanged but
//! for the number: a fresh random one and a fresh port for each question, so that nobody off the way
//! can answer in the server's place. Nothing is kept: no cache, no log.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_netproto::names::{question, Question, REFUSED, SERVFAIL, UDP_MAX};

/// Where the kernel lets every program with a way out ask.
pub const SERVICE: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 53)), 53);
/// Questions under way, connections at once.
const MOST: usize = 128;
const SESSIONS: usize = 16;
/// A server has this long before the next one is asked; a question gets an answer after this long.
const NEXT: Duration = Duration::from_millis(1_500);
const LAST: Duration = Duration::from_millis(5_000);

/// The name servers of one network.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Upstream {
    /// In the order they are asked.
    pub servers: Vec<SocketAddr>,
    /// The device's address there: the question leaves over this network's card, whichever carries
    /// the internet.
    pub from: Option<Ipv4Addr>,
}

/// Who is asked for what.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Plan {
    /// Names with this ending: this network. The longest one that fits counts.
    pub endings: Vec<(String, Upstream)>,
    /// All others.
    pub rest: Upstream,
    /// Apps (user ids) that do not use the network of `rest`: all their names there.
    pub apps: Vec<(u32, Upstream)>,
}

impl Plan {
    /// Whether anything but the one network has to be asked.
    pub fn needed(&self) -> bool {
        !self.endings.is_empty() || !self.apps.is_empty()
    }

    fn server_for(&self, q: &Question, uid: Option<u32>) -> &Upstream {
        let app = self.apps.iter().find(|(u, _)| Some(*u) == uid);
        let ending = || {
            let fits = self.endings.iter().filter(|(e, _)| q.under(e));
            fits.max_by_key(|(e, _)| e.len()).map(|(_, u)| u)
        };
        app.map(|(_, u)| u).or_else(ending).unwrap_or(&self.rest)
    }
}

/// The user who asks, out of the sender's address as the kernel writes it (`127.128.0.0/9`).
fn asker(from: &SocketAddr) -> Option<u32> {
    let IpAddr::V4(ip) = from.ip() else {
        return None;
    };
    let n = u32::from(ip);
    (n >> 23 == 0xff).then_some(n & 0x7f_ffff)
}

/// The service: its thread runs only while a plan needs it.
#[derive(Default)]
pub struct NameService {
    address: Option<SocketAddr>,
    /// It runs whatever the plan says.
    always: bool,
    plan: Plan,
    thread: Option<(Sender<Arc<Plan>>, UnixStream)>,
}

impl NameService {
    /// A service at `address` instead of [`SERVICE`] (tests).
    pub fn at(address: SocketAddr) -> NameService {
        NameService {
            address: Some(address),
            ..NameService::default()
        }
    }

    /// The one for the guests of a hotspot: it runs from the first plan on.
    pub fn for_guests(address: SocketAddr) -> NameService {
        NameService {
            always: true,
            ..NameService::at(address)
        }
    }

    /// `plan` holds from now on. Whether programs are to ask here (`false`: not needed, or the
    /// address cannot be had – then they ask the network's servers as before, and it is tried again
    /// the next time).
    pub fn set(&mut self, plan: Plan) -> bool {
        let needed = self.always || plan.needed();
        if plan == self.plan && needed == self.thread.is_some() {
            return needed;
        }
        self.plan = plan;
        if !needed {
            self.thread = None; // (the thread sees the end of its channel)
            return false;
        }
        if self.thread.is_none() {
            self.thread = start(self.address.unwrap_or(SERVICE));
        }
        if let Some((tx, wake)) = &mut self.thread {
            if tx.send(Arc::new(self.plan.clone())).is_ok() && wake.write(&[1]).is_ok() {
                return true;
            }
            self.thread = None;
        }
        false
    }
}

fn start(at: SocketAddr) -> Option<(Sender<Arc<Plan>>, UnixStream)> {
    let udp = UdpSocket::bind(at).ok()?;
    let tcp = TcpListener::bind(udp.local_addr().ok()?).ok()?;
    let (ours, theirs) = UnixStream::pair().ok()?;
    udp.set_nonblocking(true).ok()?;
    tcp.set_nonblocking(true).ok()?;
    theirs.set_nonblocking(true).ok()?;
    let (tx, rx) = channel();
    let mut desk = Desk {
        udp,
        tcp,
        plan: Arc::default(),
        under_way: Vec::new(),
        sessions: Arc::default(),
    };
    std::thread::Builder::new()
        .name("names".into())
        .stack_size(256 * 1024)
        .spawn(move || desk.run(&rx, theirs))
        .ok()?;
    Some((tx, ours))
}

/// A question that was passed on.
struct Asked {
    socket: UdpSocket,
    id: u16,
    message: Vec<u8>,
    question: Question,
    client: SocketAddr,
    /// The servers not asked yet, the next one last.
    left: Vec<SocketAddr>,
    from: Option<Ipv4Addr>,
    due: Instant,
    end: Instant,
}

struct Desk {
    udp: UdpSocket,
    tcp: TcpListener,
    plan: Arc<Plan>,
    under_way: Vec<Asked>,
    sessions: Arc<AtomicUsize>,
}

fn number() -> Option<u16> {
    let mut b = [0; 2];
    getrandom::getrandom(&mut b).ok()?;
    Some(u16::from_be_bytes(b))
}

/// A socket for questions to `server`, on this network's card.
fn socket_to(server: &SocketAddr, from: Option<Ipv4Addr>) -> std::io::Result<UdpSocket> {
    let any = match (server, from) {
        (SocketAddr::V6(_), _) => (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
        (_, from) => SocketAddr::from((from.unwrap_or(Ipv4Addr::UNSPECIFIED), 0)),
    };
    let s = UdpSocket::bind(any)?;
    s.connect(server)?;
    s.set_nonblocking(true)?;
    Ok(s)
}

impl Asked {
    /// Asks the next server; `false`: there is none left.
    fn on(&mut self, now: Instant) -> bool {
        while let Some(server) = self.left.pop() {
            let sent = number().and_then(|id| {
                let mut m = self.message.clone();
                m[..2].copy_from_slice(&id.to_be_bytes());
                let s = socket_to(&server, self.from).ok()?;
                s.send(&m).ok()?;
                Some((s, id))
            });
            if let Some((s, id)) = sent {
                (self.socket, self.id) = (s, id);
                self.due = now + NEXT;
                return true;
            }
        }
        false
    }

    /// The answer, once it is there, with the number the client gave.
    fn answer(&self) -> Option<Vec<u8>> {
        let mut b = vec![0; 65_535];
        while let Ok(n) = self.socket.recv(&mut b) {
            if self.question.answered_by(&self.message, self.id, &b[..n]) {
                b.truncate(n);
                b[..2].copy_from_slice(&self.message[..2]);
                return Some(b);
            }
        }
        None
    }
}

impl Desk {
    fn run(&mut self, rx: &Receiver<Arc<Plan>>, mut wake: UnixStream) {
        loop {
            self.wait(&wake);
            let mut b = [0u8; 16];
            while matches!(wake.read(&mut b), Ok(n) if n > 0) {}
            loop {
                match rx.try_recv() {
                    Ok(p) => self.plan = p,
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => return,
                }
            }
            let now = Instant::now();
            self.answers(now);
            for _ in 0..32 {
                if !self.next_question(now) {
                    break;
                }
            }
            while let Ok((c, from)) = self.tcp.accept() {
                self.session(c, asker(&from));
            }
        }
    }

    fn wait(&self, wake: &UnixStream) {
        use rustix::event::{poll, PollFd, PollFlags, Timespec};
        let now = Instant::now();
        let due = self.under_way.iter().map(|a| a.due.min(a.end)).min();
        let left = due.map_or(Duration::from_secs(60), |d| {
            d.saturating_duration_since(now)
        });
        let timeout = Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: i64::from(left.subsec_nanos()),
        };
        let mut fds = vec![
            PollFd::new(wake, PollFlags::IN),
            PollFd::new(&self.udp, PollFlags::IN),
            PollFd::new(&self.tcp, PollFlags::IN),
        ];
        let sockets = self.under_way.iter().map(|a| &a.socket);
        fds.extend(sockets.map(|s| PollFd::new(s, PollFlags::IN)));
        let _ = poll(&mut fds, Some(&timeout));
    }

    fn answers(&mut self, now: Instant) {
        let udp = &self.udp;
        self.under_way.retain_mut(|a| {
            let answer = a.answer().or_else(|| {
                let over = now >= a.end || now >= a.due && !a.on(now);
                over.then(|| a.question.refusal(&a.message, SERVFAIL))
            });
            if let Some(m) = &answer {
                let _ = udp.send_to(m, a.client);
            }
            answer.is_none()
        });
    }

    /// Takes one question; `false`: none waits.
    fn next_question(&mut self, now: Instant) -> bool {
        let mut b = [0; UDP_MAX];
        let Ok((n, client)) = self.udp.recv_from(&mut b) else {
            return false;
        };
        let Some(q) = question(&b[..n]) else {
            return true;
        };
        let no = q.refusal(&b[..n], REFUSED);
        let up = self.plan.server_for(&q, asker(&client));
        let mut left = up.servers.clone();
        left.reverse();
        let free = socket_to(&self.address(), None).ok();
        let Some(socket) = free.filter(|_| self.under_way.len() < MOST) else {
            let _ = self.udp.send_to(&no, client);
            return true;
        };
        let mut asked = Asked {
            socket,
            id: 0,
            message: b[..n].to_vec(),
            question: q,
            client,
            left,
            from: up.from,
            due: now,
            end: now + LAST,
        };
        if asked.on(now) {
            self.under_way.push(asked);
        } else {
            let _ = self.udp.send_to(&no, client);
        }
        true
    }

    fn address(&self) -> SocketAddr {
        self.udp.local_addr().unwrap_or(SERVICE)
    }

    /// Questions over TCP (an answer too long for a datagram): each connection on a thread of its own.
    fn session(&self, client: TcpStream, uid: Option<u32>) {
        if self.sessions.fetch_add(1, Ordering::SeqCst) >= SESSIONS {
            self.sessions.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        let (plan, sessions) = (self.plan.clone(), self.sessions.clone());
        let begun = std::thread::Builder::new()
            .name("names-tcp".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _ = serve(client, &plan, uid);
                sessions.fetch_sub(1, Ordering::SeqCst);
            });
        if begun.is_err() {
            self.sessions.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Reads all of `b` before `end`.
fn read_by(s: &mut TcpStream, mut b: &mut [u8], end: Instant) -> std::io::Result<()> {
    while !b.is_empty() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        s.set_read_timeout(Some(left))?;
        match s.read(b) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => b = &mut b[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The next message: it has [`LAST`] as a whole, so that nobody keeps a place with a byte now and
/// then.
fn read_message(s: &mut TcpStream) -> std::io::Result<Vec<u8>> {
    let end = Instant::now() + LAST;
    let mut len = [0; 2];
    read_by(s, &mut len, end)?;
    let mut m = vec![0; usize::from(u16::from_be_bytes(len))];
    read_by(s, &mut m, end)?;
    Ok(m)
}

fn write_message(s: &mut TcpStream, m: &[u8]) -> std::io::Result<()> {
    let mut out = (m.len().min(65_535) as u16).to_be_bytes().to_vec();
    out.extend_from_slice(m);
    s.write_all(&out)
}

/// Up to sixteen questions of one connection.
fn serve(mut client: TcpStream, plan: &Plan, uid: Option<u32>) -> std::io::Result<()> {
    client.set_nonblocking(false)?;
    client.set_write_timeout(Some(LAST))?;
    for _ in 0..16 {
        let m = read_message(&mut client)?;
        let Some(q) = question(&m) else {
            return Ok(());
        };
        let up = plan.server_for(&q, uid);
        let answer = up.servers.iter().find_map(|s| over_tcp(s, up.from, &m, &q));
        let answer = answer.unwrap_or_else(|| q.refusal(&m, SERVFAIL));
        write_message(&mut client, &answer)?;
    }
    Ok(())
}

/// The answer of `server` to `m`.
fn over_tcp(
    server: &SocketAddr,
    from: Option<Ipv4Addr>,
    m: &[u8],
    q: &Question,
) -> Option<Vec<u8>> {
    let mut s = connect(server, from).ok()?;
    s.set_write_timeout(Some(LAST)).ok()?;
    let id = number()?;
    let mut ask = m.to_vec();
    ask[..2].copy_from_slice(&id.to_be_bytes());
    write_message(&mut s, &ask).ok()?;
    let mut a = read_message(&mut s).ok()?;
    q.answered_by(m, id, &a).then(|| {
        a[..2].copy_from_slice(&m[..2]);
        a
    })
}

/// A connection from the device's address `from` (the standard library cannot bind one first).
fn connect(server: &SocketAddr, from: Option<Ipv4Addr>) -> std::io::Result<TcpStream> {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    use rustix::net::{
        bind, connect, socket_with, sockopt, AddressFamily, SocketFlags, SocketType,
    };
    let Some(from) = from.filter(|_| server.is_ipv4()) else {
        return TcpStream::connect_timeout(server, NEXT);
    };
    let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let s = socket_with(AddressFamily::INET, SocketType::STREAM, flags, None)?;
    bind(&s, &SocketAddr::from((from, 0)))?;
    match connect(&s, server) {
        Ok(()) | Err(rustix::io::Errno::INPROGRESS) => {}
        Err(e) => return Err(e.into()),
    }
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let end = Instant::now() + NEXT;
    let mut fds = [PollFd::new(&s, PollFlags::OUT)];
    while poll(&mut fds, Some(&timeout))? == 0 {
        if Instant::now() >= end {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    sockopt::socket_error(&s)??;
    let s = TcpStream::from(s);
    s.set_nonblocking(false)?;
    Ok(s)
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
