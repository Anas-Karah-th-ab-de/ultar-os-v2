//! A tunnel (`/dev/net/tun`, `docs/archiv/integration/vpn-sperre.md`): an interface with a program at its
//! other end. Nobody there to ask and nobody who answers – no search for a double address, no
//! router, no DHCPv6, no link-local address. What is set holds, and every packet for one of its
//! networks goes in.

use super::given::unicast;
use super::{Address, Given, Iface, Origin};
use crate::addr::{self, Ip, V6};
use alloc::vec::Vec;

/// Most networks behind a tunnel.
const MAX_NETS: usize = 64;

/// What is set at a tunnel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tunnel {
    /// its address
    pub ip: V6,
    /// the networks that are reached through it, with how many bits name them
    pub nets: Vec<(V6, u8)>,
}

/// Reads what is written to a tunnel: `tunnel <address> [<net>/<0-128>[,<net>/<0-128>…]]`, or
/// `auto` (it carries no IPv6: the inner `None`).
pub fn tunnel(line: &str) -> Option<Option<Tunnel>> {
    let mut w = line.split_whitespace();
    let first = w.next()?;
    if first == "auto" {
        return w.next().is_none().then_some(None);
    }
    let ip = crate::parse_v6(w.next().filter(|_| first == "tunnel")?).filter(|a| {
        unicast(*a) && !addr::is_link_local(*a) && matches!(Ip::from_mapped(*a), Ip::V6(_))
    })?;
    let nets = w.next().unwrap_or("").split(',').filter(|n| !n.is_empty());
    let nets = nets.map(|n| {
        let (net, len) = n.split_once('/')?;
        let len = len.parse().ok().filter(|l| *l <= 128)?;
        Some((addr::masked(crate::parse_v6(net)?, len), len))
    });
    let nets: Vec<(V6, u8)> = nets.collect::<Option<_>>()?;
    (w.next().is_none() && nets.len() <= MAX_NETS).then_some(Some(Tunnel { ip, nets }))
}

impl Iface {
    /// What the tunnel this interface is carries (`None`: it is none).
    pub fn tunnel(&self) -> Option<&Tunnel> {
        match &self.given {
            Some(Given::Tunnel(t)) => Some(t),
            _ => None,
        }
    }

    /// Puts the tunnel's address and networks into the fresh state of a start; `false`: this is no
    /// tunnel.
    pub(super) fn apply_tunnel(&mut self, now: u64) -> bool {
        let Some(t) = self.tunnel().cloned() else { return false };
        self.prefixes.extend(t.nets.iter().map(|(net, len)| (*net, *len, u64::MAX)));
        self.addresses.push(Address {
            ip: t.ip,
            len: 128,
            origin: Origin::Fixed,
            double: false,
            tentative: None,
            born: now,
            preferred: u64::MAX,
            valid: u64::MAX,
            retired: false,
        });
        true
    }
}
