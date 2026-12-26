//! One running WireGuard tunnel: a TUN interface with the tunnel's
//! addresses and routes, a UDP socket to the server, and boringtun's
//! protocol state (`Tunn`: handshake, keys, timers, encryption – reviewed
//! code, nothing of it rewritten here) on a thread of its own.
//!
//! Incoming packets are only written to the interface when their inner
//! source address lies in the peer's `AllowedIPs` (cryptokey routing).
//! For a full tunnel the default route is split in two halves through the
//! tunnel and the server keeps a host route through the old gateway, so the
//! tunnel's own packets never loop into it.

use crate::conf::{Net, TunnelConf};
use crate::ultar::Kernel;
use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_hal_netlink::rtnl::{Origin, Route, Rtnl};
use ultar_hal_netlink::tun::Tun;
use ultar_hal_netlink::NetError;

/// Name of the tunnel interface.
pub const IFNAME: &str = "ultar-vpn0";
/// MTU when the file gives none.
pub const DEFAULT_MTU: u16 = 1420;
/// Timer period of the protocol.
const TIMER: Duration = Duration::from_millis(250);
/// Largest packet.
const BUF: usize = 65_536;
/// First byte of the packet that asks the server for new keys: it answers this one at once, if it is there.
const HANDSHAKE: u8 = 1;

/// Why a tunnel could not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelError {
    /// No TUN device in this kernel.
    NoTun,
    /// The server's name could not be resolved.
    Resolve,
    /// The kernel refused (interface, address, route, socket).
    Kernel(NetError),
}

impl std::fmt::Display for TunnelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TunnelError::NoTun => f.write_str("no tun device"),
            TunnelError::Resolve => f.write_str("server name not resolved"),
            TunnelError::Kernel(e) => write!(f, "kernel: {e}"),
        }
    }
}

impl std::error::Error for TunnelError {}

impl From<NetError> for TunnelError {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Unavailable => TunnelError::NoTun,
            other => TunnelError::Kernel(other),
        }
    }
}

pub(crate) fn io(e: std::io::Error) -> TunnelError {
    TunnelError::Kernel(NetError::Kernel(e.raw_os_error().unwrap_or(5)))
}

/// What the tunnel reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Time since the last handshake.
    pub handshake_age: Option<Duration>,
    /// Bytes received.
    pub rx: u64,
    /// Bytes sent.
    pub tx: u64,
    /// How long the server has left a handshake without an answer.
    pub silent: Option<Duration>,
    /// Where it is, as far as is known.
    pub server: Option<SocketAddr>,
}

/// A running tunnel; stopped (interface removed) when dropped.
pub struct Tunnel {
    stop: Arc<AtomicBool>,
    wake: UnixStream,
    stats: Arc<Mutex<Stats>>,
    thread: Option<std::thread::JoinHandle<()>>,
    server_route: Option<Route>,
    /// It carries IPv6.
    six: Arc<AtomicBool>,
    /// The server has another address now.
    moved: Arc<Mutex<Option<SocketAddr>>>,
}

/// `ip` lies in `net`.
pub fn contains(net: &Net, ip: &IpAddr) -> bool {
    let (base, prefix) = net;
    let bits = |a: &IpAddr| -> (u128, u32) {
        match a {
            IpAddr::V4(v) => (u128::from(u32::from(*v)) << 96, 32),
            IpAddr::V6(v) => (u128::from(*v), 128),
        }
    };
    let ((b, bl), (i, il)) = (bits(base), bits(ip));
    if bl != il {
        return false;
    }
    let p = u32::from(*prefix).min(bl);
    p == 0 || (b ^ i) >> (128 - p) == 0
}

/// The addresses of the server, IPv4 first.
fn resolve(conf: &TunnelConf) -> Result<Vec<SocketAddr>, TunnelError> {
    let mut list: Vec<SocketAddr> = (conf.endpoint.host.as_str(), conf.endpoint.port)
        .to_socket_addrs()
        .map_err(|_| TunnelError::Resolve)?
        .collect();
    list.sort_by_key(SocketAddr::is_ipv6);
    (!list.is_empty())
        .then_some(list)
        .ok_or(TunnelError::Resolve)
}

/// The first address there is a way to (nothing is sent for that), else the first. The lock names it.
fn choose(list: &[SocketAddr], kernel: Option<&Kernel>) -> Result<SocketAddr, TunnelError> {
    let named = |a: &SocketAddr| kernel.map_or(Ok(()), |k| k.server(a));
    let way = |a: &SocketAddr| {
        let s = UdpSocket::bind(own_end(a, 0));
        s.and_then(|s| s.connect(a)).is_ok()
    };
    if list.len() > 1 {
        for a in list {
            named(a)?;
            if way(a) {
                return Ok(*a);
            }
        }
    }
    named(&list[0])?;
    Ok(list[0])
}

pub(crate) fn halves(v6: bool) -> [Net; 2] {
    if v6 {
        [
            (IpAddr::from([0u16; 8]), 1),
            (IpAddr::from([0x8000u16, 0, 0, 0, 0, 0, 0, 0]), 1),
        ]
    } else {
        [
            (IpAddr::from([0u8; 4]), 1),
            (IpAddr::from([128u8, 0, 0, 0]), 1),
        ]
    }
}

/// Addresses, MTU, up, routes; the server's host route when needed.
fn configure(
    name: &str,
    conf: &TunnelConf,
    server: &SocketAddr,
) -> Result<Option<Route>, TunnelError> {
    let mut rtnl = Rtnl::open()?;
    let link = rtnl.link(name)?;
    rtnl.set_mtu(link.index, u32::from(conf.mtu.unwrap_or(DEFAULT_MTU)))?;
    for (a, p) in &conf.addresses {
        rtnl.add_address(link.index, *a, *p)?;
    }
    rtnl.set_up(link.index, true)?;
    let mut server_route = None;
    let route = |dst: IpAddr, prefix: u8| Route {
        dst,
        prefix,
        gateway: None,
        oif: link.index,
        metric: 0,
        origin: Origin::Static,
    };
    for (net, prefix) in &conf.allowed {
        if *prefix > 0 {
            rtnl.add_route(&route(*net, *prefix))?;
            continue;
        }
        let v6 = net.is_ipv6();
        if v6 == server.is_ipv6() && server_route.is_none() {
            let old = rtnl
                .routes(v6)?
                .into_iter()
                .find(|r| r.prefix == 0 && r.oif != link.index);
            if let Some(old) = old {
                let host = Route {
                    dst: server.ip(),
                    prefix: if v6 { 128 } else { 32 },
                    metric: 0,
                    ..old
                };
                rtnl.add_route(&host)?;
                server_route = Some(host);
            }
        }
        for (dst, p) in halves(v6) {
            rtnl.add_route(&route(dst, p))?;
        }
    }
    Ok(server_route)
}

/// Where the tunnel's own packets are sent from: any address of the server's family.
fn own_end(server: &SocketAddr, port: u16) -> SocketAddr {
    if server.is_ipv6() {
        (std::net::Ipv6Addr::UNSPECIFIED, port).into()
    } else {
        (std::net::Ipv4Addr::UNSPECIFIED, port).into()
    }
}

/// The protocol's state for the tunnel of `conf`.
fn protocol(conf: &TunnelConf, index: u32) -> Tunn {
    Tunn::new(
        StaticSecret::from(conf.private_key.0),
        PublicKey::from(conf.peer_key),
        conf.preshared.as_ref().map(|k| k.0),
        conf.keepalive,
        index,
        None,
    )
}

impl Tunnel {
    /// Starts the tunnel of `conf` with the TUN device below `root`.
    pub fn start(root: &Path, conf: &TunnelConf, index: u32) -> Result<Tunnel, TunnelError> {
        // on the Ultar kernel nothing goes around a full tunnel from here on, not even while the
        // server's name is looked for
        let mut kernel = Kernel::at(root, conf);
        if let Some(k) = &kernel {
            k.looking()?;
        }
        let server = choose(&resolve(conf)?, kernel.as_ref())?;
        let bind = own_end(&server, conf.listen_port.unwrap_or(0));
        let tun = Tun::open(root, IFNAME)?;
        let udp = UdpSocket::bind(bind).map_err(io)?;
        udp.set_nonblocking(true).map_err(io)?;
        let server_route = match &mut kernel {
            Some(k) => {
                k.configure(tun.name(), conf, &server)?;
                None
            }
            None => configure(tun.name(), conf, &server)?,
        };
        let six = kernel.as_ref().is_none_or(Kernel::carries_ipv6);
        let six = Arc::new(AtomicBool::new(six));
        let (wake, wake_rx) = UnixStream::pair().map_err(io)?;
        wake_rx.set_nonblocking(true).map_err(io)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(Stats::default()));
        let moved = Arc::new(Mutex::new(None));
        let mut engine = Engine {
            tun,
            udp,
            tunn: protocol(conf, index),
            peer: server,
            allowed: conf.allowed.clone(),
            kernel,
            wake: wake_rx,
            stop: stop.clone(),
            stats: stats.clone(),
            six: six.clone(),
            moved: moved.clone(),
            asked: None,
        };
        let thread = std::thread::Builder::new()
            .name("wireguard".into())
            .spawn(move || engine.run())
            .map_err(io)?;
        Ok(Tunnel {
            stop,
            wake,
            stats,
            thread: Some(thread),
            server_route,
            six,
            moved,
        })
    }

    /// The server's name says it is at `to` now (an address of the same family): the tunnel goes on there.
    pub fn move_to(&mut self, to: SocketAddr) {
        if let (Some(old), Ok(mut rtnl)) = (self.server_route, Rtnl::open()) {
            let new = Route {
                dst: to.ip(),
                ..old
            };
            if rtnl.add_route(&new).is_ok() {
                let _ = rtnl.del_route(&old);
                self.server_route = Some(new);
            }
        }
        if let Ok(mut m) = self.moved.lock() {
            *m = Some(to);
        }
        let _ = std::io::Write::write(&mut self.wake, &[1]);
    }

    /// Whether it carries IPv6 now.
    pub fn carries_ipv6(&self) -> bool {
        self.six.load(Ordering::Relaxed)
    }

    /// What the tunnel reports now.
    pub fn stats(&self) -> Stats {
        self.stats.lock().map(|s| *s).unwrap_or_default()
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::io::Write::write(&mut self.wake, &[1]);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let (Some(r), Ok(mut rtnl)) = (self.server_route.take(), Rtnl::open()) {
            let _ = rtnl.del_route(&r);
        }
    }
}

struct Engine {
    tun: Tun,
    udp: UdpSocket,
    tunn: Tunn,
    peer: SocketAddr,
    allowed: Vec<Net>,
    kernel: Option<Kernel>,
    wake: UnixStream,
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<Stats>>,
    six: Arc<AtomicBool>,
    moved: Arc<Mutex<Option<SocketAddr>>>,
    /// The first handshake without an answer.
    asked: Option<Instant>,
}

impl Engine {
    /// Sends `p` to the server.
    fn say(&mut self, p: &[u8]) {
        if p.first() == Some(&HANDSHAKE) {
            self.asked.get_or_insert_with(Instant::now);
        }
        let _ = self.udp.send_to(p, self.peer);
    }

    /// Asks the server for keys; `anew`: also while an earlier question is open.
    fn begin(&mut self, b: &mut [u8], anew: bool) {
        if let TunnResult::WriteToNetwork(p) = self.tunn.format_handshake_initiation(b, anew) {
            self.say(p);
        }
    }

    /// Goes on with the server at its new address, when it has one.
    fn follow(&mut self, b: &mut [u8]) {
        let to = self.moved.lock().ok().and_then(|mut m| m.take());
        let Some(to) = to.filter(|t| *t != self.peer) else {
            return;
        };
        if let Some(k) = &self.kernel {
            let _ = k.server(&to);
        }
        (self.peer, self.asked) = (to, None);
        self.begin(b, true);
    }

    fn run(&mut self) {
        let mut a = vec![0u8; BUF];
        let mut b = vec![0u8; BUF + 64];
        self.begin(&mut b, false);
        let mut timer = Instant::now();
        while !self.stop.load(Ordering::SeqCst) {
            self.wait();
            self.follow(&mut b);
            self.outgoing(&mut a, &mut b);
            self.incoming(&mut a, &mut b);
            if timer.elapsed() >= TIMER {
                timer = Instant::now();
                if let TunnResult::WriteToNetwork(p) = self.tunn.update_timers(&mut b) {
                    self.say(p);
                }
                if let Some(k) = &mut self.kernel {
                    let _ = k.look_again(&self.peer);
                    self.six.store(k.carries_ipv6(), Ordering::Relaxed);
                }
                let (age, tx, rx, _, _) = self.tunn.stats();
                if let Ok(mut s) = self.stats.lock() {
                    *s = Stats {
                        handshake_age: age,
                        rx: rx as u64,
                        tx: tx as u64,
                        silent: self.asked.map(|at| at.elapsed()),
                        server: Some(self.peer),
                    };
                }
            }
        }
    }

    fn wait(&mut self) {
        let t = Timespec {
            tv_sec: 0,
            tv_nsec: TIMER.as_nanos() as i64,
        };
        let mut fds = [
            PollFd::new(&self.wake, PollFlags::IN),
            PollFd::from_borrowed_fd(self.tun.fd(), PollFlags::IN),
            PollFd::from_borrowed_fd(self.udp.as_fd(), PollFlags::IN),
        ];
        let _ = poll(&mut fds, Some(&t));
        let mut drain = [0u8; 16];
        while matches!(self.wake.read(&mut drain), Ok(n) if n > 0) {}
    }

    fn outgoing(&mut self, a: &mut [u8], b: &mut [u8]) {
        for _ in 0..256 {
            let Ok(Some(n)) = self.tun.read(a) else {
                return;
            };
            if let TunnResult::WriteToNetwork(p) = self.tunn.encapsulate(&a[..n], b) {
                self.say(p);
            }
        }
    }

    fn incoming(&mut self, a: &mut [u8], b: &mut [u8]) {
        for _ in 0..256 {
            let Ok((n, from)) = self.udp.recv_from(a) else {
                return;
            };
            let mut first = true;
            loop {
                let data: &[u8] = if first { &a[..n] } else { &[] };
                let src = first.then_some(from.ip());
                let result = self.tunn.decapsulate(src, data, b);
                if first && !matches!(result, TunnResult::Err(_)) {
                    self.asked = None; // (only the server has the keys for such a packet)
                }
                first = false;
                match result {
                    TunnResult::WriteToNetwork(p) => {
                        let _ = self.udp.send_to(p, from);
                    }
                    TunnResult::WriteToTunnelV4(p, src) => {
                        self.deliver(p, IpAddr::V4(src), from);
                        break;
                    }
                    TunnResult::WriteToTunnelV6(p, src) => {
                        self.deliver(p, IpAddr::V6(src), from);
                        break;
                    }
                    TunnResult::Done | TunnResult::Err(_) => break,
                }
            }
        }
    }

    fn deliver(&mut self, packet: &[u8], inner: IpAddr, from: SocketAddr) {
        // An authenticated packet: the server may have moved (roaming).
        if self.peer != from {
            if let Some(k) = &self.kernel {
                let _ = k.server(&from);
            }
            self.peer = from;
        }
        if self.allowed.iter().any(|n| contains(n, &inner)) {
            let _ = self.tun.write(packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks_and_errors() {
        let n = |s: &str, p| (s.parse::<IpAddr>().unwrap(), p);
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(contains(&n("10.0.0.0", 8), &ip("10.200.1.1")));
        assert!(!contains(&n("10.0.0.0", 8), &ip("11.0.0.1")));
        assert!(contains(&n("0.0.0.0", 0), &ip("8.8.8.8")));
        assert!(!contains(&n("0.0.0.0", 0), &ip("::1")));
        assert!(contains(&n("fd00::", 64), &ip("fd00::5")));
        assert!(!contains(&n("fd00::", 64), &ip("fd01::5")));
        assert!(contains(&n("10.9.0.2", 32), &ip("10.9.0.2")));
        assert!(!contains(&n("10.9.0.2", 32), &ip("10.9.0.3")));
        assert_eq!(halves(false)[1], n("128.0.0.0", 1));
        assert_eq!(halves(true)[1], n("8000::", 1));
        assert_eq!(TunnelError::from(NetError::Unavailable), TunnelError::NoTun);
        assert!(!TunnelError::Resolve.to_string().is_empty());
        assert!(!TunnelError::Kernel(NetError::Timeout)
            .to_string()
            .is_empty());
    }
}
