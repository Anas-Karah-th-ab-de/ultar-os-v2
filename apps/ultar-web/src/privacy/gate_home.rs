//! The gate of one address in the home network (a router, a printer, a store of files) that the
//! person let the browser open, and where a name leads there.
//!
//! The gate of the internet never changes: whatever the person allows, a page from the internet
//! gets to no device of the home network through it. A page of the home network has a gate of
//! its own ([`super::Gate::start_home`]) and an engine session of its own that knows no other
//! way (`WebEngine::create_home_tab`): no cookie, no store and no connection is shared. That
//! gate connects to **one** address, the allowed one, on any of its ports:
//!
//! * a request that names this address, or a name that leads to it now, goes there;
//! * every other one is refused – another device, this device, the internet, and also the name
//!   that was allowed, once it leads elsewhere (DNS rebinding).
//!
//! This device itself is never reached: not its loopback, and no address of its own cards.
//!
//! In IPv6 the devices at home have public addresses, too. They are told apart from the internet
//! by the network this device is in ([`Net::is_near`]), and treated like the private ones.

use super::turns::{Turn, Turns};
use super::Refusal;
use crate::engine::reader::public_addresses;
use crate::privacy::guard::home_ip;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

/// How long a device of the home network may take to answer.
const NEAR: Duration = Duration::from_secs(5);

/// The network, as the gates use it; the tests put one of their own here.
pub trait Net: Send + Sync {
    /// The addresses `host` has now.
    fn look_up(&self, host: &str) -> Vec<IpAddr>;
    /// Whether `ip` is an address of this device.
    fn is_own(&self, ip: IpAddr) -> bool;
    /// Whether `ip` lies in the network this device is in, though it is a public one (IPv6).
    fn is_near(&self, ip: IpAddr) -> bool;
    /// A connection to a device of the home network.
    fn connect(&self, to: SocketAddr) -> io::Result<TcpStream>;
}

/// The network of this device.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

impl Net for System {
    fn look_up(&self, host: &str) -> Vec<IpAddr> {
        let found = (host, 0).to_socket_addrs();
        found.map_or_else(|_| Vec::new(), |all| all.map(|a| a.ip()).collect())
    }

    /// (What is sent to an address of this device carries it as its sender, too.)
    fn is_own(&self, ip: IpAddr) -> bool {
        ip.is_loopback() || sender(ip) == Some(ip)
    }

    /// (What is sent into this device's own network leaves from the address it has there.)
    fn is_near(&self, ip: IpAddr) -> bool {
        sender(ip).is_some_and(|own| same_network(own, ip))
    }

    fn connect(&self, to: SocketAddr) -> io::Result<TcpStream> {
        let there = TcpStream::connect_timeout(&to, NEAR)?;
        if there.local_addr()?.ip() == to.ip() {
            return Err(io::Error::other("an address of this device"));
        }
        Ok(there)
    }
}

/// The address this device sends from to `ip`; `None`: there is no way. (Nothing is sent: a
/// datagram socket only chooses the way.)
fn sender(ip: IpAddr) -> Option<IpAddr> {
    let any: IpAddr = match ip {
        IpAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        IpAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect((ip, 9)).ok()?;
    socket.local_addr().ok().map(|a| a.ip())
}

/// Whether two IPv6 addresses lie in one network: the first half names it (RFC 4291, 2.5.4).
/// In IPv4 a home has private addresses, which say it themselves.
fn same_network(one: IpAddr, other: IpAddr) -> bool {
    match (one, other) {
        (IpAddr::V6(one), IpAddr::V6(other)) => one.segments()[..4] == other.segments()[..4],
        _ => false,
    }
}

/// Whether `ip` is that of a device in the home network.
fn at_home(net: &dyn Net, ip: IpAddr) -> bool {
    home_ip(ip) || net.is_near(ip)
}

/// The addresses of `all` on the internet: those a page from there may reach.
pub fn outside(net: &dyn Net, all: &[SocketAddr]) -> Vec<SocketAddr> {
    let public = public_addresses(all).into_iter();
    public.filter(|a| !net.is_near(a.ip())).collect()
}

/// Where a name or an address leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leads {
    /// To this device of the home network.
    Home(IpAddr),
    /// To this device itself.
    Here,
    /// Nowhere the home network's gate could go: nobody knows the name, or it is one of the
    /// internet.
    Elsewhere,
}

/// Where `host` (a name, or an address without brackets) leads now.
pub fn leads(net: &dyn Net, host: &str) -> Leads {
    let all = addresses(net, host);
    if all.iter().any(|ip| net.is_own(*ip)) {
        return Leads::Here;
    }
    let home = all.into_iter().find(|ip| at_home(net, *ip));
    home.map_or(Leads::Elsewhere, Leads::Home)
}

/// The addresses of `host`, a name or an address, each in its plain spelling.
pub(super) fn addresses(net: &dyn Net, host: &str) -> Vec<IpAddr> {
    match host.parse::<IpAddr>() {
        Ok(ip) => vec![ip.to_canonical()],
        Err(_) => {
            let found = net.look_up(host).into_iter();
            found.map(|ip| ip.to_canonical()).collect()
        }
    }
}

/// The one address a gate of the home network connects to.
#[derive(Clone)]
pub struct Home {
    ip: IpAddr,
    net: Arc<dyn Net>,
    turns: Turns,
}

impl fmt::Debug for Home {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Home({})", self.ip)
    }
}

impl Home {
    /// The device at `ip`; `None` for anything that is not in the home network, and for this
    /// device.
    pub fn new(ip: IpAddr, net: Arc<dyn Net>) -> Option<Home> {
        let ip = ip.to_canonical();
        let turns = Turns::default();
        let home = at_home(&*net, ip) && !net.is_own(ip);
        home.then_some(Home { ip, net, turns })
    }

    /// A connection to `host:port`, only if that is this address now, and at home still (a
    /// public one is somebody else's once this device is in another network).
    pub(super) fn reach(&self, host: &str, port: u16) -> Result<TcpStream, Refusal> {
        let there = addresses(&*self.net, host).contains(&self.ip);
        if !there || !at_home(&*self.net, self.ip) {
            return Err(Refusal::Forbidden);
        }
        let there = SocketAddr::new(self.ip, port);
        self.net.connect(there).map_err(|_| Refusal::Unreachable)
    }

    /// The place of a new tunnel to `port`, over `site`, among those to this device.
    pub(super) fn turn(&self, port: u16, site: &TcpStream) -> Option<Turn> {
        self.turns.enter(port, site)
    }
}

#[cfg(test)]
#[path = "gate_home_tests.rs"]
mod tests;
