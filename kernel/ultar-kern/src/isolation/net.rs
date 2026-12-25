//! Network isolation of cells (stage 3, `docs/archiv/integration/zell-netz.md`): network namespaces and the
//! "internet only" barrier.
//!
//! * A **network namespace** (`unshare`/`clone` with `CLONE_NEWNET`) gets its own loopback: its
//!   sockets on `127.0.0.0/8` see only each other (ports and abstract Unix names are its own), nothing
//!   of the host's loopback and nothing from the network card – a listening socket in it is never
//!   reachable from outside. Without the barrier a namespace has no way out at all (`ENETUNREACH`).
//! * The **barrier** ([`PR_ULTAR_NET_GUARD`]) is a per-process mark like `no_new_privs`: inherited by
//!   every child, kept across `execve`, never cleared. A marked process may only reach the internet:
//!   no host loopback, no address of this device, no broadcast or multicast, no private or link-local
//!   network – except the DNS servers the kernel's network configuration names, on port 53. In a
//!   namespace of its own the barrier opens the way out (filtered as above); in the host namespace it
//!   also forbids listening and binding a fixed port, so the process can never offer a service there.
//! * The barrier has a wider form for an app the person gave the local network (a printer, a NAS):
//!   [`PR_ULTAR_NET_GUARD_LAN`] lets the private and link-local ranges through as well. This device –
//!   its loopback, every address of its cards – broadcast, multicast and the shared range stay closed.
//!   It can only be chosen by a process without a barrier; from there the way leads to the narrow form,
//!   never back.
//!
//! The host (namespace 0) without the barrier behaves as before.

use core::sync::atomic::{AtomicU64, Ordering};
use ultar_firewall::Ip;
use ultar_ip6::addr::embedded_v4;
use ultar_ip6::guard::{place, Place};

/// `clone`/`unshare` flag: new network namespace.
pub const CLONE_NEWNET: u64 = 0x4000_0000;
/// `prctl` option: set the "internet only" barrier on the caller (and so on every later child). There
/// is no way to clear it. Returns 0.
pub const PR_ULTAR_NET_GUARD: u64 = 0x554c_5202;
/// `prctl` option: set the barrier in its form "internet and the local network" ([`Guard::Lan`]). `EPERM` for
/// a caller that carries the narrow one already: nothing widens it. Returns 0.
pub const PR_ULTAR_NET_GUARD_LAN: u64 = 0x554c_5212;
/// `prctl` option: the caller's barrier: 0 none, 1 "internet only", 2 "internet and the local network".
pub const PR_ULTAR_NET_GUARD_GET: u64 = 0x554c_5203;
/// `prctl` option: the caller's network namespace number (0 = the host's).
pub const PR_ULTAR_NET_NS_GET: u64 = 0x554c_5204;

/// `prctl` option: no network at all for the caller (and so for every later child): `socket(AF_INET)` and `socket(AF_INET6)` are
/// `EACCES` from now on, loopback included; Unix sockets stay. There is no way to clear it. Returns 0.
/// (Service files: `netz = "aus"`, OFFEN-PLAN 7.33 a.)
pub const PR_ULTAR_NET_OFF: u64 = 0x554c_5210;
/// `prctl` option: 1 if the caller has no network, else 0.
pub const PR_ULTAR_NET_OFF_GET: u64 = 0x554c_5211;

/// The host's network namespace.
pub const HOST: u64 = 0;

const EPERM: i64 = 1;
const EACCES: i64 = 13;
const ENETUNREACH: i64 = 101;
const DNS_PORT: u16 = 53;

static NEXT_NS: AtomicU64 = AtomicU64::new(1);

/// May the calling process open an internet socket? Asked by `socket()`, the only place where one comes
/// into being for a process without a listener. A socket another process hands over
/// (`SCM_RIGHTS`) or leaves open across `execve` keeps working: its maker had the network and gave
/// it away on purpose.
pub fn may_open() -> Result<(), i64> {
    match crate::syscall::with(|p| p.g.iso.netz_aus) {
        Some(true) => Err(-EACCES),
        _ => Ok(()),
    }
}

/// Number of a new, empty network namespace.
pub fn new_namespace() -> u64 {
    NEXT_NS.fetch_add(1, Ordering::Relaxed)
}

/// The barrier, from open to narrow: of two that meet (a socket's maker and its user) the later one counts.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Guard {
    /// None.
    Open,
    /// The internet and the local network, nothing of this device.
    Lan,
    /// The internet only.
    Internet,
}

impl Guard {
    /// The answer to [`PR_ULTAR_NET_GUARD_GET`] (1 is the older, narrow form: programs that only know
    /// it take the wide one for "not the barrier I asked for").
    pub fn number(self) -> i64 {
        match self {
            Guard::Open => 0,
            Guard::Internet => 1,
            Guard::Lan => 2,
        }
    }

    /// Whether there is a barrier at all.
    pub fn on(self) -> bool {
        self != Guard::Open
    }
}

/// The caller's barrier becomes `to`: only ever narrower (`EPERM` otherwise).
pub fn set_guard(to: Guard) -> i64 {
    crate::syscall::with(|p| {
        let now = &mut p.g.iso.net.guard;
        if *now > to {
            return -EPERM;
        }
        *now = to;
        0
    })
    .unwrap_or(-EPERM)
}

/// The network side of a process: its namespace and whether it carries the barrier.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NetView {
    /// Network namespace (0 = host).
    pub ns: u64,
    /// The barrier.
    pub guard: Guard,
}

impl NetView {
    /// The view of programs the kernel starts.
    pub const HOST: NetView = NetView { ns: HOST, guard: Guard::Open };

    /// The calling process's view (the host's if there is no process).
    pub fn current() -> NetView {
        crate::syscall::with(|p| p.g.iso.net).unwrap_or(NetView::HOST)
    }

    /// May this view send to `ip:port` (connect, a datagram)? `dev` describes this device's addresses.
    pub fn may_reach(self, ip: Ip, port: u16, dev: &Device) -> Result<(), i64> {
        match ip {
            Ip::V4(a) => self.may_reach4(a, port, dev),
            Ip::V6(a) => self.may_reach6(a, port, dev),
        }
    }

    /// The same for IPv6 (`ultar_ip6::guard`): what is around this device counts as the local
    /// network even with public addresses, and an address that leads into IPv4 (NAT64) is judged as
    /// the IPv4 address behind it.
    fn may_reach6(self, ip: [u8; 16], port: u16, dev: &Device) -> Result<(), i64> {
        if Ip::V6(ip).is_loopback() {
            return if self.ns == HOST && self.guard.on() { Err(-EACCES) } else { Ok(()) };
        }
        if !self.guard.on() {
            return if self.ns == HOST { Ok(()) } else { Err(-ENETUNREACH) };
        }
        if port == DNS_PORT && crate::ip6::is_dns(ip) {
            return Ok(());
        }
        match place(ip, &crate::ip6::all_own()) {
            Place::Internet => embedded_v4(ip).map_or(Ok(()), |a| self.may_reach4(a, port, dev)),
            Place::Lan if self.guard == Guard::Lan => Ok(()),
            Place::Lan | Place::Closed => Err(-EACCES),
        }
    }

    fn may_reach4(self, ip: [u8; 4], port: u16, dev: &Device) -> Result<(), i64> {
        if is_loopback(ip) {
            // the device's name service is there for whoever has a way out (`socket/names.rs`)
            if self.guard.on() && crate::socket::names::is(Ip::V4(ip), port) {
                return Ok(());
            }
            // the loopback of a namespace is its own; the host's is closed to the barrier
            return if self.ns == HOST && self.guard.on() { Err(-EACCES) } else { Ok(()) };
        }
        if !self.guard.on() {
            return if self.ns == HOST { Ok(()) } else { Err(-ENETUNREACH) };
        }
        if port == DNS_PORT && ip != [0; 4] && dev.dns.contains(&ip) {
            return Ok(());
        }
        // every card's address and network, not only those of the first one
        let own = ip == dev.ip || ip == dev.broadcast || crate::route::own(ip) || crate::route::broadcast(ip);
        // (what is around this device is its local network, whatever addresses it has)
        let around = crate::route::around(ip);
        if own || (around || is_local_network(ip)) && !(self.guard == Guard::Lan && (around || is_lan(ip))) {
            return Err(-EACCES);
        }
        Ok(())
    }

    /// May this view bind `ip:port`? Inside a namespace every address is its own; on the host the
    /// barrier allows only the wildcard address with a port the kernel chooses (an outgoing socket).
    pub fn may_bind(self, ip: Ip, port: u16) -> Result<(), i64> {
        if self.ns == HOST && self.guard.on() && (!ip.is_any() || port != 0) {
            return Err(-EACCES);
        }
        Ok(())
    }

    /// May this view listen? Not on the host with the barrier (no service on the device's addresses).
    pub fn may_listen(self) -> Result<(), i64> {
        if self.ns == HOST && self.guard.on() {
            return Err(-EACCES);
        }
        Ok(())
    }
}

/// This device's addresses as the network configuration has them (all zero before an address).
#[derive(Clone, Copy, Debug)]
pub struct Device {
    /// Own address.
    pub ip: [u8; 4],
    /// Broadcast address of the own network.
    pub broadcast: [u8; 4],
    /// The DNS servers (up to two; zero = none).
    pub dns: [[u8; 4]; 2],
}

/// `127.0.0.0/8`.
pub fn is_loopback(ip: [u8; 4]) -> bool {
    ip[0] == 127
}

/// Addresses the barrier never lets through: unspecified, private, shared (CGNAT), link-local,
/// multicast, reserved and broadcast ranges.
fn is_local_network(ip: [u8; 4]) -> bool {
    let [a, b, ..] = ip;
    a == 0
        || a == 10
        || a == 172 && (16..32).contains(&b)
        || a == 192 && b == 168
        || a == 169 && b == 254
        || a == 100 && (64..128).contains(&b)
        || a >= 224
}

/// The part of [`is_local_network`] where a home's or an office's devices are: private and link-local
/// addresses. The shared range (CGNAT, private networks laid over the internet) is none of it.
fn is_lan(ip: [u8; 4]) -> bool {
    matches!(ip, [10, ..] | [172, 16..=31, ..] | [192, 168, ..] | [169, 254, ..])
}
