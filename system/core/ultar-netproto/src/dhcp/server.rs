//! DHCPv4 server for a hotspot (RFC 2131 4.3, `docs/OFFEN-PLAN.md` 8.1): one subnet, one
//! pool, the device itself as router and name server. Like the client it has no sockets:
//! the caller feeds every datagram that arrives on UDP port 67 with the time in seconds
//! and sends the answer ([`Reply`]) from port 67 to port 68.
//!
//! Rules:
//! * Only requests (`op` 1) of the plain Ethernet kind are read; anything else, and a
//!   message without a type, is ignored.
//! * An address is given to one hardware address at a time; a client keeps its address
//!   while its lease (or a fresh offer) holds, and gets it again after a new start.
//! * An offer is held for [`OFFER_SECONDS`]; a request that names another server ends it.
//! * A request for an address that is not this client's (or outside the pool) gets a NAK,
//!   so a client that moved from another network asks anew at once.
//! * A declined address (the client found it in use) is not offered for
//!   [`DECLINED_SECONDS`]; a released one is free at once.
//! * The pool bounds the number of clients: when it is empty, a new client gets nothing.
//! * A client that renews an address this server knows nothing of (it started anew meanwhile)
//!   keeps it when nobody else has it: it uses it right now, and there is no other server here.

use super::msg::{opt, Message, MessageType, BROADCAST};
use crate::Mac;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

/// How long an offer is held for the client it was made to.
pub const OFFER_SECONDS: u64 = 60;
/// How long an address a client declined is left out.
pub const DECLINED_SECONDS: u64 = 600;
/// Shortest lease handed out.
pub const MIN_LEASE: u32 = 60;

/// The network the server hands out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The server's own address (router and, without `dns`, name server).
    pub server: Ipv4Addr,
    /// Prefix length of the subnet (8–30).
    pub prefix: u8,
    /// First address of the pool.
    pub first: Ipv4Addr,
    /// Last address of the pool.
    pub last: Ipv4Addr,
    /// Lease time in seconds (at least [`MIN_LEASE`]).
    pub lease: u32,
    /// Name servers given out (empty: the server itself).
    pub dns: Vec<Ipv4Addr>,
}

/// Why a configuration is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// Prefix outside 8–30.
    Prefix,
    /// The pool is empty, leaves the subnet, holds the subnet's own or broadcast address,
    /// or holds the server.
    Pool,
    /// Lease shorter than [`MIN_LEASE`].
    Lease,
}

/// An answer to send from port 67 to port 68.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The message.
    pub bytes: Vec<u8>,
    /// Where to: the client's address when it has one in use (renewing), else the
    /// broadcast address.
    pub to: Ipv4Addr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Offered,
    Bound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Binding {
    address: Ipv4Addr,
    hold: Hold,
    until: u64,
}

/// A client with an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    /// Its hardware address.
    pub mac: Mac,
    /// Its address.
    pub address: Ipv4Addr,
    /// What it calls itself, as far as one can show it.
    pub name: Option<String>,
}

/// The server of one interface.
#[derive(Debug)]
pub struct Server {
    config: Config,
    bindings: BTreeMap<Mac, Binding>,
    names: BTreeMap<Mac, String>,
    declined: BTreeMap<Ipv4Addr, u64>,
}

/// The name a client gave itself: letters, digits and what stands in a name between them, at most
/// 63 of them. (Anybody can send one: nothing in it steers a terminal or turns the writing.)
fn name_of(m: &Message) -> Option<String> {
    let raw = m.options.iter().find(|o| o.0 == opt::NAME)?;
    let text = String::from_utf8_lossy(&raw.1);
    let shown = |c: &char| c.is_alphanumeric() || " -_.'".contains(*c);
    let name: String = text.chars().filter(shown).take(63).collect();
    Some(name.trim().to_owned()).filter(|n| !n.is_empty())
}

fn mask(prefix: u8) -> u32 {
    u32::MAX << (32 - u32::from(prefix))
}

impl Config {
    fn check(&self) -> Result<(), ConfigError> {
        if !(8..=30).contains(&self.prefix) {
            return Err(ConfigError::Prefix);
        }
        if self.lease < MIN_LEASE {
            return Err(ConfigError::Lease);
        }
        let m = mask(self.prefix);
        let net = u32::from(self.server) & m;
        let (first, last) = (u32::from(self.first), u32::from(self.last));
        let inside = |a: u32| a & m == net && a != net && a != net | !m;
        let server = u32::from(self.server);
        if first > last || !inside(first) || !inside(last) || (first..=last).contains(&server) {
            return Err(ConfigError::Pool);
        }
        Ok(())
    }

    fn in_pool(&self, a: Ipv4Addr) -> bool {
        (u32::from(self.first)..=u32::from(self.last)).contains(&u32::from(a))
    }
}

impl Server {
    /// A server for `config`.
    pub fn new(config: Config) -> Result<Server, ConfigError> {
        config.check()?;
        Ok(Server {
            config,
            bindings: BTreeMap::new(),
            names: BTreeMap::new(),
            declined: BTreeMap::new(),
        })
    }

    /// The addresses given out now: hardware address, address, end of the lease (seconds).
    pub fn leases(&self) -> Vec<(Mac, Ipv4Addr, u64)> {
        self.bindings
            .iter()
            .filter(|(_, b)| b.hold == Hold::Bound)
            .map(|(mac, b)| (*mac, b.address, b.until))
            .collect()
    }

    /// The clients with an address, in the order of their addresses.
    pub fn guests(&self) -> Vec<Guest> {
        let mut all: Vec<Guest> = (self.leases().into_iter())
            .map(|(mac, address, _)| Guest {
                mac,
                address,
                name: self.names.get(&mac).cloned(),
            })
            .collect();
        all.sort_by_key(|g| g.address);
        all
    }

    /// Forgets what ran out by `now`.
    pub fn expire(&mut self, now: u64) {
        self.bindings.retain(|_, b| b.until > now);
        self.names.retain(|mac, _| self.bindings.contains_key(mac));
        self.declined.retain(|_, until| *until > now);
    }

    fn taken(&self, address: Ipv4Addr, by: &Mac) -> bool {
        self.declined.contains_key(&address)
            || self
                .bindings
                .iter()
                .any(|(mac, b)| mac != by && b.address == address)
    }

    fn free(&self, mac: &Mac, wish: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
        let fits = |a: Ipv4Addr| self.config.in_pool(a) && !self.taken(a, mac);
        if let Some(own) = self.bindings.get(mac).map(|b| b.address) {
            if fits(own) {
                return Some(own);
            }
        }
        if let Some(a) = wish.filter(|a| fits(*a)) {
            return Some(a);
        }
        (u32::from(self.config.first)..=u32::from(self.config.last))
            .map(Ipv4Addr::from)
            .find(|a| fits(*a))
    }

    /// Handles one datagram that arrived on port 67 at `now` (seconds); the answer to send.
    pub fn handle(&mut self, datagram: &[u8], now: u64) -> Option<Reply> {
        self.expire(now);
        let m = Message::parse(datagram).ok()?;
        if m.op != 1 {
            return None;
        }
        match m.kind()? {
            MessageType::Discover => self.discover(&m, now),
            MessageType::Request => {
                let answer = self.request(&m, now);
                // (only of a client with an address: their number is bounded)
                if let Some(name) = name_of(&m).filter(|_| self.bindings.contains_key(&m.chaddr)) {
                    self.names.insert(m.chaddr, name);
                }
                answer
            }
            MessageType::Decline => {
                self.decline(&m, now);
                None
            }
            MessageType::Release => {
                self.release(&m);
                None
            }
            _ => None,
        }
    }

    fn ours(&self, m: &Message) -> Option<bool> {
        m.address(opt::SERVER).map(|s| s == self.config.server)
    }

    fn discover(&mut self, m: &Message, now: u64) -> Option<Reply> {
        let address = self.free(&m.chaddr, m.address(opt::REQUESTED))?;
        let until = match self.bindings.get(&m.chaddr) {
            // a client that still holds its lease keeps it while it asks again
            Some(b) if b.address == address && b.hold == Hold::Bound => b.until,
            _ => now + OFFER_SECONDS,
        };
        let hold = self
            .bindings
            .get(&m.chaddr)
            .filter(|b| b.address == address)
            .map_or(Hold::Offered, |b| b.hold);
        self.bindings.insert(
            m.chaddr,
            Binding {
                address,
                hold,
                until,
            },
        );
        Some(self.answer(m, MessageType::Offer, address))
    }

    fn request(&mut self, m: &Message, now: u64) -> Option<Reply> {
        match self.ours(m) {
            // the client chose another server: our offer ends
            Some(false) => {
                let offered = self.bindings.get(&m.chaddr).map(|b| b.hold);
                if offered == Some(Hold::Offered) {
                    self.bindings.remove(&m.chaddr);
                }
                return None;
            }
            // selecting: the address of our offer
            Some(true) => {}
            // init-reboot (requested address) or renewing/rebinding (ciaddr)
            None => {}
        }
        let wanted = m.address(opt::REQUESTED).or_else(|| {
            let c = m.ciaddr;
            (!c.is_unspecified()).then_some(c)
        })?;
        let known = self.bindings.get(&m.chaddr).map(|b| b.address);
        let free = self.config.in_pool(wanted) && !self.taken(wanted, &m.chaddr);
        let in_use = m.ciaddr == wanted;
        if known.is_none() && self.ours(m).is_none() && free && !in_use {
            // a client this server has no record of, for a free address (after a new
            // start of the hotspot): silent (RFC 2131 4.3.2); it asks anew when its
            // request times out. An address another client holds gets a NAK.
            return None;
        }
        let kept = known.is_none() && self.ours(m).is_none() && free && in_use;
        if !kept && known != Some(wanted) || self.taken(wanted, &m.chaddr) {
            self.bindings.remove(&m.chaddr);
            return Some(self.nak(m));
        }
        self.bindings.insert(
            m.chaddr,
            Binding {
                address: wanted,
                hold: Hold::Bound,
                until: now + u64::from(self.config.lease),
            },
        );
        Some(self.answer(m, MessageType::Ack, wanted))
    }

    fn decline(&mut self, m: &Message, now: u64) {
        if self.ours(m) != Some(true) {
            return;
        }
        let Some(address) = m.address(opt::REQUESTED) else {
            return;
        };
        let held = self
            .bindings
            .get(&m.chaddr)
            .is_some_and(|b| b.address == address);
        if held {
            self.bindings.remove(&m.chaddr);
            self.declined.insert(address, now + DECLINED_SECONDS);
        }
    }

    fn release(&mut self, m: &Message) {
        let held = self
            .bindings
            .get(&m.chaddr)
            .is_some_and(|b| b.address == m.ciaddr);
        if held && self.ours(m) != Some(false) {
            self.bindings.remove(&m.chaddr);
        }
    }

    fn reply(&self, m: &Message, options: Vec<(u8, Vec<u8>)>, yiaddr: Ipv4Addr) -> Reply {
        let renewing = !m.ciaddr.is_unspecified();
        let bytes = Message {
            op: 2,
            xid: m.xid,
            flags: m.flags | if renewing { 0 } else { BROADCAST },
            ciaddr: m.ciaddr,
            yiaddr,
            chaddr: m.chaddr,
            options,
        }
        .to_bytes();
        Reply {
            bytes,
            to: if renewing {
                m.ciaddr
            } else {
                Ipv4Addr::BROADCAST
            },
        }
    }

    fn answer(&self, m: &Message, kind: MessageType, address: Ipv4Addr) -> Reply {
        let c = &self.config;
        let lease = c.lease;
        let dns: Vec<u8> = if c.dns.is_empty() {
            c.server.octets().to_vec()
        } else {
            c.dns.iter().take(3).flat_map(|a| a.octets()).collect()
        };
        let options = vec![
            (opt::TYPE, vec![kind as u8]),
            (opt::SERVER, c.server.octets().to_vec()),
            (opt::LEASE, lease.to_be_bytes().to_vec()),
            (opt::T1, (lease / 2).to_be_bytes().to_vec()),
            (opt::T2, (lease / 8 * 7).to_be_bytes().to_vec()),
            (opt::MASK, mask(c.prefix).to_be_bytes().to_vec()),
            (opt::ROUTER, c.server.octets().to_vec()),
            (opt::DNS, dns),
        ];
        self.reply(m, options, address)
    }

    fn nak(&self, m: &Message) -> Reply {
        let options = vec![
            (opt::TYPE, vec![MessageType::Nak as u8]),
            (opt::SERVER, self.config.server.octets().to_vec()),
        ];
        let mut reply = self.reply(m, options, Ipv4Addr::UNSPECIFIED);
        // a NAK always goes to everyone: the client may not hold the address
        reply.to = Ipv4Addr::BROADCAST;
        reply
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
