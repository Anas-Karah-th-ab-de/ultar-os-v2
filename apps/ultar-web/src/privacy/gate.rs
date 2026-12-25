//! The way out of the full engine on the direct route (the TV box, `ultar-web --direct`): an
//! HTTP proxy of the browser on 127.0.0.1, given to the engine instead of the internet itself
//! (`engine::remote::HostConfig::proxy`). WebKit sends every request through it.
//!
//! It reaches **only addresses on the internet**: every name is resolved here and every
//! address checked ([`home::outside`]) before a connection is made – after a redirect too,
//! and when a name changes its address between two requests (DNS rebinding). A page of the
//! full engine therefore never reaches this device or the local network, as with the reader
//! engine (`engine::reader::public_dns`) and with Tor on the other devices. In IPv6 the
//! devices at home have public addresses, too: those of the network this device is in are
//! refused like the private ones.
//!
//! It serves **only processes of the browser's own user** (the engine runs under it): a TCP
//! connection carries no credentials, so the kernel's table of connections names the user at
//! the other end (`ultar_hal_system::tcp_peers`). A secret in the proxy address would not do:
//! the engine's command line can be read by every process of the box.
//!
//! * `CONNECT host:port` (HTTPS, WebSocket over TLS): `200`, then a tunnel.
//! * A request in absolute form (`GET http://host/path`, plain HTTP): it goes on in origin
//!   form with `Connection: close` – one request per connection – and the proxy's own headers
//!   are taken away.
//! * Anything else `400`, an address off the internet `403`, a name that cannot be reached
//!   `502`, each of these two with a page that says so ([`pages::Pages`]); a connection of another
//!   user is closed without an answer.
//!
//! **Through Tor** (the browser's setting `tor`, [`Gate::start_via`]): the gate checks the request
//! the same way, but does not resolve the name itself – it asks Tor's SOCKS port to connect to the
//! name (SOCKS5 with the name, RFC 1928, user and password RFC 1929), so neither the name nor the
//! page reaches the network outside Tor. The engine needs no password for it: the gate has it.
//!
//! **Into the home network** a gate of its own leads to each address the person allowed, for the
//! pages of that address alone ([`home`]).

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[path = "gate_home.rs"]
pub mod home;
#[path = "gate_pages.rs"]
pub mod pages;
#[path = "gate_sites.rs"]
pub mod sites;
#[path = "gate_socks.rs"]
mod socks;
use home::{Home, Net, System};
use pages::Pages;
use sites::Sites;
pub use socks::Socks;

/// Connections at the same time at most (WebKit keeps a few per site).
pub const MAX_CONNECTIONS: usize = 128;
/// The longest request head taken.
const MAX_HEAD: usize = 16 * 1024;
/// How long a request head may take to arrive.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);
/// How long one address of a site may take to answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Bytes copied at a time (fewer system calls on the slow CPU of the box).
const CHUNK: usize = 64 * 1024;
/// Stack of the threads of a connection: they only copy (the box is 32 bit, 1 GiB).
const STACK: usize = 128 * 1024;

/// The running gate; it serves until the browser ends.
#[derive(Debug)]
pub struct Gate {
    addr: SocketAddrV4,
    sites: Sites,
}

/// Where a gate leads.
enum Reach {
    /// To every address on the internet.
    Internet(Arc<dyn Net>),
    /// To every name, through Tor's port.
    Tor(Socks, Arc<dyn Net>),
    /// To one address in the home network.
    Home(Home),
}

impl Reach {
    fn connect(&self, host: &str, port: u16) -> Result<TcpStream, Refusal> {
        match self {
            Reach::Internet(net) => reach(&**net, host, port),
            Reach::Tor(socks, net) => reach_via(socks, &**net, host, port),
            Reach::Home(home) => home.reach(host, port),
        }
    }
}

/// How the gate reaches a site, what it says when it does not, and to whom.
struct Way {
    reach: Reach,
    pages: Pages,
    sites: Sites,
}

impl Gate {
    /// Listens on a free port of 127.0.0.1 and serves in its own threads.
    pub fn start() -> io::Result<Gate> {
        Gate::start_via(None, Pages::default())
    }

    /// Like [`Gate::start`]; with `socks` every site is reached through that proxy by its name,
    /// and `pages` say why nothing was opened.
    pub fn start_via(socks: Option<Socks>, pages: Pages) -> io::Result<Gate> {
        Gate::start_in(Arc::new(System), socks, pages)
    }

    /// The same with the names and the neighbours of `net`.
    pub fn start_in(net: Arc<dyn Net>, socks: Option<Socks>, pages: Pages) -> io::Result<Gate> {
        let reach = match socks {
            Some(socks) => Reach::Tor(socks, net),
            None => Reach::Internet(net),
        };
        Gate::open(reach, pages)
    }

    /// A gate that leads to `home` and nowhere else.
    pub fn start_home(home: Home, pages: Pages) -> io::Result<Gate> {
        Gate::open(Reach::Home(home), pages)
    }

    fn open(reach: Reach, pages: Pages) -> io::Result<Gate> {
        let sites = Sites::default();
        let told = sites.clone();
        let way = Arc::new(Way {
            reach,
            pages,
            sites,
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let SocketAddr::V4(addr) = listener.local_addr()? else {
            return Err(io::Error::other("the gate is not on IPv4"));
        };
        let open = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new()
            .name("gate".into())
            .stack_size(STACK)
            .spawn(move || {
                for client in listener.incoming().flatten() {
                    // Full: the new connection waits for a free place instead of being closed
                    // unanswered – WebKit showed "Connection terminated unexpectedly" for the
                    // whole page (YouTube in the app, G1 17.12.2026).
                    let waited = wait_for_place(&open);
                    if !waited {
                        let _ = writeln!(io::stderr(), "ultar-web: gate: full ({MAX_CONNECTIONS} connections) – one closed unanswered");
                        continue;
                    }
                    let slot = Arc::new(std::sync::Mutex::new(Some(client)));
                    if !spawn_conn(slot, open.clone(), way.clone(), addr) {
                        open.fetch_sub(1, Ordering::SeqCst);
                        let _ = writeln!(io::stderr(), "ultar-web: gate: no thread for a connection – closed unanswered");
                    }
                }
            })?;
        Ok(Gate { addr, sites: told })
    }

    /// Which sites it reached, and why not the others: for the browser's window.
    pub fn sites(&self) -> Sites {
        self.sites.clone()
    }

    /// The proxy for the engine (`http://127.0.0.1:port`).
    pub fn proxy_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Where it listens.
    pub fn addr(&self) -> SocketAddrV4 {
        self.addr
    }
}

/// How long a new connection waits at most for a free place.
const PLACE_WAIT: Duration = Duration::from_secs(20);

/// Takes a place for one connection; waits while all are taken (up to [`PLACE_WAIT`]).
fn wait_for_place(open: &AtomicUsize) -> bool {
    let until = std::time::Instant::now() + PLACE_WAIT;
    loop {
        let now = open.load(Ordering::SeqCst);
        if now < MAX_CONNECTIONS
            && open
                .compare_exchange(now, now + 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Serves the connection in `slot` on a thread of its own; a failed thread start (the cell's
/// limit of processes reached for a moment) is tried again for a while. The place in `open` is
/// given back when the connection ends; `false`: no thread, the place is still taken.
fn spawn_conn(
    slot: Arc<std::sync::Mutex<Option<TcpStream>>>,
    open: Arc<AtomicUsize>,
    way: Arc<Way>,
    addr: SocketAddrV4,
) -> bool {
    for _ in 0..50 {
        let (slot, count, way) = (slot.clone(), open.clone(), way.clone());
        let spawned = std::thread::Builder::new()
            .name("gate-conn".into())
            .stack_size(STACK)
            .spawn(move || {
                let client = slot.lock().ok().and_then(|mut c| c.take());
                if let Some(client) = client {
                    if own_user(&client, addr) {
                        let _ = serve(client, &way);
                    } else {
                        // the app's log says why a page got no answer (no address in it)
                        let _ = writeln!(
                            io::stderr(),
                            "ultar-web: gate: a connection of another user (or the kernel's table without it) – no answer"
                        );
                    }
                }
                count.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// `ULTAR_WEB_GATE_TRACE=1` (lab and `shot` only, never set by the browser): one stderr line per
/// connection with the site, the answer and the bytes – the addresses are the person's history,
/// so they never reach the log otherwise.
fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ULTAR_WEB_GATE_TRACE").is_ok_and(|v| v == "1"))
}

/// Whether the other end of `client` belongs to the user the gate runs as.
fn own_user(client: &TcpStream, gate: SocketAddrV4) -> bool {
    let Ok(SocketAddr::V4(peer)) = client.peer_addr() else {
        return false;
    };
    matches!(
        ultar_hal_system::tcp_peers::loopback_users(peer, gate),
        Ok(Some((theirs, ours))) if theirs == ours
    )
}

/// What a request asks for.
#[derive(Debug, PartialEq)]
enum Ask {
    /// A tunnel to `host:port`.
    Tunnel { host: String, port: u16 },
    /// One plain HTTP request; `head` is what goes on to the site.
    Plain {
        host: String,
        port: u16,
        head: Vec<u8>,
    },
}

/// Why a request is refused.
#[derive(Debug, PartialEq)]
enum Refusal {
    BadRequest,
    Forbidden,
    Unreachable,
    TooLarge,
}

impl Refusal {
    fn status(&self) -> &'static str {
        match self {
            Refusal::BadRequest => "400 Bad Request",
            Refusal::Forbidden => "403 Forbidden",
            Refusal::Unreachable => "502 Bad Gateway",
            Refusal::TooLarge => "431 Request Header Fields Too Large",
        }
    }
}

/// Serves one connection of the engine.
fn serve(mut client: TcpStream, way: &Way) -> io::Result<()> {
    client.set_read_timeout(Some(HEAD_TIMEOUT))?;
    let (head, rest) = match read_head(&mut client) {
        Ok(read) => read,
        Err(refusal) => return answer(&mut client, &refusal, ""),
    };
    let ask = match parse(&head) {
        Ok(ask) => ask,
        Err(refusal) => return answer(&mut client, &refusal, ""),
    };
    let (host, port) = match &ask {
        Ask::Tunnel { host, port } | Ask::Plain { host, port, .. } => (host.as_str(), *port),
    };
    let reached = way.reach.connect(host, port);
    let started = std::time::Instant::now();
    let target = format!("{host}:{port}");
    let (mut site, _runs) = match reached {
        Ok(site) => (site, way.sites.reached(host)),
        Err(refusal) => {
            way.sites.note(host, &refusal);
            if tracing() {
                let _ = writeln!(
                    io::stderr(),
                    "gate-trace: {target} refused {}",
                    refusal.status()
                );
            }
            // (a tunnel that is not made and `HEAD` have no page)
            let page = match &ask {
                Ask::Plain { head, .. } if !head.starts_with(b"HEAD ") => way.pages.of(&refusal),
                _ => "",
            };
            return answer(&mut client, &refusal, page);
        }
    };
    client.set_read_timeout(None)?;
    let _ = client.set_nodelay(true);
    let _ = site.set_nodelay(true);
    match ask {
        Ask::Tunnel { .. } => client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?,
        Ask::Plain { head, .. } => site.write_all(&head)?,
    }
    site.write_all(&rest)?;
    if tracing() {
        let ms = started.elapsed().as_millis();
        let _ = writeln!(io::stderr(), "gate-trace: {target} open ms {ms}");
    }
    let (up, down) = splice(client, site)?;
    if tracing() {
        let ms = started.elapsed().as_millis();
        let _ = writeln!(
            io::stderr(),
            "gate-trace: {target} ms {ms} | up {up} | down {down}"
        );
    }
    Ok(())
}

/// The request head (up to the empty line) and what came after it.
fn read_head(client: &mut TcpStream) -> Result<(Vec<u8>, Vec<u8>), Refusal> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        match find(&buf, b"\r\n\r\n") {
            Some(end) if end + 4 <= MAX_HEAD => {
                let rest = buf.split_off(end + 4);
                return Ok((buf, rest));
            }
            Some(_) => return Err(Refusal::TooLarge),
            None if buf.len() >= MAX_HEAD => return Err(Refusal::TooLarge),
            None => {}
        }
        match client.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(Refusal::BadRequest),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Reads a request head.
fn parse(head: &[u8]) -> Result<Ask, Refusal> {
    let text = std::str::from_utf8(head).map_err(|_| Refusal::BadRequest)?;
    let mut lines = text.split("\r\n");
    let line = lines.next().unwrap_or_default();
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Refusal::BadRequest);
    };
    if !version.starts_with("HTTP/1.") || !token(method) {
        return Err(Refusal::BadRequest);
    }
    if method == "CONNECT" {
        let (host, port) = authority(target, None)?;
        return Ok(Ask::Tunnel { host, port });
    }
    let rest = strip_prefix_ignore_case(target, "http://").ok_or(Refusal::BadRequest)?;
    let (auth, path) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let path = if path.starts_with('?') {
        format!("/{path}")
    } else {
        path.to_string()
    };
    let (host, port) = authority(auth, Some(80))?;
    let mut out = format!("{method} {path} {version}\r\n");
    for header in lines.filter(|l| !l.is_empty()) {
        let name = header.split(':').next().unwrap_or_default().trim();
        if HOP_BY_HOP.iter().any(|h| name.eq_ignore_ascii_case(h)) {
            continue;
        }
        out.push_str(header);
        out.push_str("\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");
    Ok(Ask::Plain {
        host,
        port,
        head: out.into_bytes(),
    })
}

/// Headers between the engine and the proxy, not for the site.
const HOP_BY_HOP: [&str; 4] = [
    "proxy-authorization",
    "proxy-connection",
    "connection",
    "keep-alive",
];

fn token(method: &str) -> bool {
    !method.is_empty() && method.bytes().all(|b| b.is_ascii_uppercase())
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// `host:port`, `[v6]:port` or, with a default port, a host alone.
fn authority(text: &str, default_port: Option<u16>) -> Result<(String, u16), Refusal> {
    let (host, port) = if let Some(v6) = text.strip_prefix('[') {
        let (host, after) = v6.split_once(']').ok_or(Refusal::BadRequest)?;
        (host, after.strip_prefix(':'))
    } else {
        match text.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (text, None),
        }
    };
    let port = match port {
        Some(p) => p.parse::<u16>().map_err(|_| Refusal::BadRequest)?,
        None => default_port.ok_or(Refusal::BadRequest)?,
    };
    let fine = |b: u8| b.is_ascii_alphanumeric() || b"-._:".contains(&b);
    if host.is_empty() || port == 0 || !host.bytes().all(fine) {
        return Err(Refusal::BadRequest);
    }
    Ok((host.to_ascii_lowercase(), port))
}

/// A connection to the site, only to an address on the internet.
fn reach(net: &dyn Net, host: &str, port: u16) -> Result<TcpStream, Refusal> {
    let all = home::addresses(net, host).into_iter();
    let all: Vec<_> = all.map(|ip| SocketAddr::new(ip, port)).collect();
    let allowed = home::outside(net, &all);
    if allowed.is_empty() {
        return Err(if all.is_empty() {
            Refusal::Unreachable
        } else {
            Refusal::Forbidden
        });
    }
    allowed
        .iter()
        .find_map(|addr| TcpStream::connect_timeout(addr, CONNECT_TIMEOUT).ok())
        .ok_or(Refusal::Unreachable)
}

/// A connection to `host:port` through the SOCKS5 proxy `socks`, by name (the proxy resolves it).
/// A host that is an address must be on the internet ([`home::outside`]); a name ending in
/// `.local` or `localhost` is refused here, the rest is Tor's to reach.
fn reach_via(socks: &Socks, net: &dyn Net, host: &str, port: u16) -> Result<TcpStream, Refusal> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        if home::outside(net, &[SocketAddr::new(ip, port)]).is_empty() {
            return Err(Refusal::Forbidden);
        }
    }
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
        return Err(Refusal::Forbidden);
    }
    if host.is_empty() || host.len() > 255 {
        return Err(Refusal::Unreachable);
    }
    let mut s = TcpStream::connect_timeout(&SocketAddr::V4(socks.addr), CONNECT_TIMEOUT)
        .map_err(|_| Refusal::Unreachable)?;
    socks::connect(&mut s, socks, host, port).map_err(|_| Refusal::Unreachable)?;
    Ok(s)
}

fn answer(client: &mut TcpStream, refusal: &Refusal, page: &str) -> io::Result<()> {
    let status = refusal.status();
    let _ = writeln!(io::stderr(), "ultar-web: gate: {status}");
    let kind = match page {
        "" => "",
        _ => "Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n",
    };
    let len = page.len();
    write!(
        client,
        "HTTP/1.1 {status}\r\n{kind}Content-Length: {len}\r\nConnection: close\r\n\r\n{page}"
    )?;
    client.flush()?;
    // A close with unread bytes waiting (a head too long, a request body) is a reset, and the reset
    // can overtake the answer: the engine then sees "connection reset" instead of the status (seen
    // under load, 16.12.2026). So the answer is finished first and what is still coming is read away,
    // a little and briefly.
    let _ = client.shutdown(std::net::Shutdown::Write);
    let _ = client.set_read_timeout(Some(std::time::Duration::from_millis(200)));
    let mut sink = [0u8; 4096];
    let mut budget: usize = 64 * 1024;
    while budget > 0 {
        match io::Read::read(client, &mut sink) {
            Ok(0) | Err(_) => break,
            Ok(n) => budget = budget.saturating_sub(n),
        }
    }
    Ok(())
}

/// Copies both ways. Either end closing ends the connection: the engine closing its side ends
/// the tunnel at once (else a site keeping an idle HTTP/2 connection open held two threads and
/// a place of [`MAX_CONNECTIONS`] for minutes, until new connections were refused).
fn splice(client: TcpStream, site: TcpStream) -> io::Result<(Flow, Flow)> {
    let (mut client_in, mut site_out) = (client.try_clone()?, site.try_clone()?);
    let up = std::thread::Builder::new()
        .name("gate-up".into())
        .stack_size(STACK)
        .spawn(move || {
            let sent = pump(&mut client_in, &mut site_out);
            let _ = site_out.shutdown(Shutdown::Both);
            sent
        })?;
    let (mut site_in, mut client_out) = (site, client);
    let down = pump(&mut site_in, &mut client_out);
    let _ = client_out.shutdown(Shutdown::Both);
    let _ = site_in.shutdown(Shutdown::Both);
    let up = up.join().unwrap_or_default();
    Ok((up, down))
}

/// What one direction carried: bytes, and (for the trace) the first reads with their time.
#[derive(Default)]
struct Flow {
    bytes: u64,
    first: Vec<(u128, usize)>,
}

impl std::fmt::Display for Flow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.bytes)?;
        for (ms, n) in &self.first {
            write!(f, " {n}@{ms}")?;
        }
        Ok(())
    }
}

/// Copies until the end or an error.
fn pump(from: &mut TcpStream, to: &mut TcpStream) -> Flow {
    let mut buf = vec![0u8; CHUNK];
    let mut flow = Flow::default();
    let start = std::time::Instant::now();
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return flow,
            Ok(n) => n,
            // a signal is no end of the connection
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return flow,
        };
        if tracing() && flow.first.len() < 6 {
            flow.first.push((start.elapsed().as_millis(), n));
        }
        if to.write_all(&buf[..n]).is_err() {
            return flow;
        }
        flow.bytes += n as u64;
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
