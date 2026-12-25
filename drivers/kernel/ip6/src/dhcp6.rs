//! The DHCPv6 client of one interface (RFC 8415): one address where the router says that addresses
//! are given out (`M` in its advertisement), the name servers alone where it says "other
//! configuration" (`O`).
//!
//! The client says what the interface sends anyway and nothing about the device: its identifier
//! (DUID) is random and new with every start of the kernel and every change of the Ethernet address
//! (RFC 7844, RFC 6355), no name, no vendor.
//!
//! An answer counts only with the number of the question (24 random bits) and this client's
//! identifier in it; who sent it is checked by the interface (`iface.rs`: from a link-local address
//! on this link). One address is taken, the first usable one; two hosts with it are noticed by the
//! usual search (`Iface::duplicate`), then it is declined.

use crate::addr::{self, V6};
use crate::packet::first16;
use alloc::vec::Vec;

/// Port of the client.
pub const CLIENT_PORT: u16 = 546;
/// Port of servers and relay agents.
pub const SERVER_PORT: u16 = 547;
/// `ff02::1:2`, every server and relay agent on the link.
pub const AGENTS: V6 = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 2];

const SOLICIT: u8 = 1;
const ADVERTISE: u8 = 2;
const REQUEST: u8 = 3;
const RENEW: u8 = 5;
const REBIND: u8 = 6;
const REPLY: u8 = 7;
const DECLINE: u8 = 9;
const ASK: u8 = 11;

const OPT_CLIENT: u16 = 1;
const OPT_SERVER: u16 = 2;
const OPT_IA: u16 = 3;
const OPT_ADDRESS: u16 = 5;
const OPT_WISHES: u16 = 6;
const OPT_PREFERENCE: u16 = 7;
const OPT_ELAPSED: u16 = 8;
const OPT_STATUS: u16 = 13;
const OPT_DNS: u16 = 23;
const OPT_REFRESH: u16 = 32;
const OPT_SOL_MAX: u16 = 82;
const OPT_ASK_MAX: u16 = 83;

/// The one association of addresses of this client (its identifier is the interface's alone).
const IAID: [u8; 4] = [0, 0, 0, 1];
/// Longest server identifier (RFC 8415 §11.1).
const MAX_SERVER: usize = 130;
/// Most name servers taken.
const MAX_DNS: usize = 4;
/// First waiting time and longest one, in ms (RFC 8415 §7.6).
const SECOND: u64 = 1_000;
const HOUR: u64 = 3_600_000;
const REQUEST_MAX: u64 = 30_000;
const REQUEST_TRIES: u8 = 10;
const DECLINE_TRIES: u8 = 4;
const RENEW_FIRST: u64 = 10_000;
const RENEW_MAX: u64 = 600_000;
/// Pause after an address somebody else had.
const AFTER_DECLINE: u64 = 10_000;

/// What there is to get.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Want {
    /// Nothing: the router gives no hint of a server.
    #[default]
    Nothing,
    /// The name servers.
    Servers,
    /// An address (and the name servers).
    Address,
}

/// A given address and its times in seconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lease {
    /// the address
    pub ip: V6,
    /// for new connections
    pub preferred: u32,
    /// at all
    pub valid: u32,
}

/// What an answer changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum News {
    /// Nothing for the interface.
    Nothing,
    /// An address, new or kept for longer.
    Lease(Lease),
    /// The address is taken back.
    Gone(V6),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Phase {
    #[default]
    Idle,
    /// who gives addresses?
    Solicit,
    Request,
    Bound,
    Renew,
    Rebind,
    /// somebody else has the address
    Decline,
    /// asks for the name servers alone
    Ask,
    /// has them
    Told,
}

impl Phase {
    fn word(self) -> &'static str {
        match self {
            Phase::Idle => "off",
            Phase::Solicit => "solicit",
            Phase::Request => "request",
            Phase::Bound => "bound",
            Phase::Renew => "renew",
            Phase::Rebind => "rebind",
            Phase::Decline => "decline",
            Phase::Ask => "ask",
            Phase::Told => "told",
        }
    }

    /// The message of the phase, its first and its longest waiting time.
    fn sends(self) -> Option<(u8, u64, u64)> {
        Some(match self {
            Phase::Solicit => (SOLICIT, SECOND, HOUR),
            Phase::Request => (REQUEST, SECOND, REQUEST_MAX),
            Phase::Renew => (RENEW, RENEW_FIRST, RENEW_MAX),
            Phase::Rebind => (REBIND, RENEW_FIRST, RENEW_MAX),
            Phase::Decline => (DECLINE, SECOND, HOUR),
            Phase::Ask => (ASK, SECOND, HOUR),
            Phase::Idle | Phase::Bound | Phase::Told => return None,
        })
    }
}

/// A server and its offer.
#[derive(Clone, Debug, Default)]
struct Server {
    id: Vec<u8>,
    preference: u8,
    ip: V6,
}

/// The client of one interface.
#[derive(Debug, Default)]
pub struct Client {
    id: [u8; 16],
    want: Want,
    phase: Phase,
    xid: [u8; 3],
    /// when this exchange began, when the next message is due, the last waiting time, messages so
    /// far
    began: u64,
    next: u64,
    wait: u64,
    tries: u8,
    /// longest waiting times the server named, in ms (0: the RFC's)
    longest: u64,
    /// the best offer so far, then the server the address is from
    server: Option<Server>,
    /// when to renew, to ask any server, and when the address ends
    times: [u64; 3],
    dns: Vec<V6>,
}

/// The options of a message, cut off at the first that does not fit.
struct Options<'a>(&'a [u8]);

impl<'a> Iterator for Options<'a> {
    type Item = (u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let h: &[u8; 4] = self.0.first_chunk()?;
        let len = usize::from(u16::from_be_bytes([h[2], h[3]]));
        let data = self.0.get(4..4 + len)?;
        self.0 = &self.0[4 + len..];
        Some((u16::from_be_bytes([h[0], h[1]]), data))
    }
}

fn number(b: &[u8]) -> Option<u32> {
    b.first_chunk().map(|b| u32::from_be_bytes(*b))
}

fn add(m: &mut Vec<u8>, option: u16, data: &[u8]) {
    m.extend_from_slice(&option.to_be_bytes());
    m.extend_from_slice(&(data.len() as u16).to_be_bytes());
    m.extend_from_slice(data);
}

/// `secs` from `now` (0xffffffff: for ever).
fn from(now: u64, secs: u32) -> u64 {
    if secs == u32::MAX {
        u64::MAX
    } else {
        now + u64::from(secs) * SECOND
    }
}

/// What a server said about addresses.
struct Answer {
    server: Server,
    lease: Option<Lease>,
    /// it does not give one, or does not know the association
    refused: bool,
    /// it takes one back
    ended: bool,
    t1: u32,
    t2: u32,
    dns: Vec<V6>,
    refresh: Option<u32>,
    longest: Option<u32>,
}

/// Whether an interface may have the given address.
fn usable(ip: V6) -> bool {
    ip[0] != 0 && !addr::is_multicast(ip) && !addr::is_link_local(ip)
}

impl Answer {
    /// Reads the options of an answer to the client `id`; `None`: not for it, or without a server.
    fn read(options: &[u8], id: &[u8]) -> Option<Answer> {
        let mut a = Answer {
            server: Server::default(),
            lease: None,
            refused: false,
            ended: false,
            t1: 0,
            t2: 0,
            dns: Vec::new(),
            refresh: None,
            longest: None,
        };
        let mut mine = false;
        for (kind, d) in Options(options) {
            match kind {
                OPT_CLIENT => mine = d == id,
                OPT_SERVER if (1..=MAX_SERVER).contains(&d.len()) => a.server.id = d.to_vec(),
                OPT_PREFERENCE if d.len() == 1 => a.server.preference = d[0],
                OPT_STATUS if d.first_chunk() != Some(&[0, 0]) => a.refused = true,
                OPT_IA if d.len() >= 12 && d[..4] == IAID => a.association(d)?,
                OPT_DNS => {
                    let servers = d.chunks_exact(16).filter_map(first16);
                    let good = servers.filter(|d| usable(*d) || addr::is_link_local(*d));
                    a.dns = good.take(MAX_DNS).collect();
                }
                OPT_REFRESH => a.refresh = number(d),
                OPT_SOL_MAX | OPT_ASK_MAX => {
                    a.longest = number(d).filter(|s| (60..=86400).contains(s));
                }
                _ => {}
            }
        }
        (mine && !a.server.id.is_empty()).then_some(a)
    }

    /// The association of addresses; `None`: its times contradict each other (the whole answer is
    /// dropped).
    fn association(&mut self, d: &[u8]) -> Option<()> {
        (self.t1, self.t2) = (number(&d[4..])?, number(&d[8..])?);
        if self.t2 != 0 && self.t1 > self.t2 {
            return None;
        }
        for (kind, d) in Options(&d[12..]) {
            match kind {
                OPT_ADDRESS if d.len() >= 24 => {
                    let l = Lease {
                        ip: first16(d)?,
                        preferred: number(&d[16..])?,
                        valid: number(&d[20..])?,
                    };
                    if l.valid == 0 {
                        self.ended = true;
                    } else if self.lease.is_none() && usable(l.ip) && l.preferred <= l.valid {
                        self.lease = Some(l);
                        self.server.ip = l.ip;
                    }
                }
                OPT_STATUS if d.first_chunk() != Some(&[0, 0]) => self.refused = true,
                _ => {}
            }
        }
        Some(())
    }
}

impl Client {
    /// The link is up under a new Ethernet address, or for the first time: another identifier.
    pub fn rename(&mut self, random: &mut dyn FnMut() -> u64) {
        self.id[..8].copy_from_slice(&random().to_be_bytes());
        self.id[8..].copy_from_slice(&random().to_be_bytes());
    }

    /// The link is gone, or DHCP is not wanted any more: everything but the identifier is
    /// forgotten.
    pub fn stop(&mut self) {
        *self = Client { id: self.id, ..Client::default() };
    }

    /// A router said what there is to get. More than before begins at once; less changes nothing
    /// (RFC 4861 §6.3.4).
    pub fn want(&mut self, want: Want, now: u64, random: &mut dyn FnMut() -> u64) {
        if want > self.want {
            self.want = want;
            let first = if want == Want::Address {
                Phase::Solicit
            } else {
                Phase::Ask
            };
            self.begin(first, now, random);
            // not all devices of a house at once when the router comes back (RFC 8415 §18.2.1)
            self.next = now + random() % SECOND;
        }
    }

    /// The name servers.
    pub fn dns(&self) -> &[V6] {
        &self.dns
    }

    /// Where the client stands, for the state file.
    pub fn word(&self) -> &'static str {
        self.phase.word()
    }

    fn begin(&mut self, phase: Phase, now: u64, random: &mut dyn FnMut() -> u64) {
        let x = random().to_be_bytes();
        self.xid = [x[0], x[1], x[2]];
        (self.phase, self.began, self.next, self.wait, self.tries) = (phase, now, now, 0, 0);
    }

    /// Somebody else has the given address: the server learns it, later another one is asked for.
    pub fn duplicate(&mut self, now: u64, random: &mut dyn FnMut() -> u64) {
        if matches!(self.phase, Phase::Bound | Phase::Renew | Phase::Rebind) {
            self.begin(Phase::Decline, now, random);
        }
    }

    /// Time passed: the message to send now, if one is due.
    pub fn tick(&mut self, now: u64, random: &mut dyn FnMut() -> u64) -> Option<Vec<u8>> {
        match self.phase {
            // (the interface drops the address by its own time)
            Phase::Bound | Phase::Renew | Phase::Rebind if now >= self.times[2] => {
                self.again(now, random)
            }
            Phase::Bound if now >= self.times[0] => self.begin(Phase::Renew, now, random),
            Phase::Renew if now >= self.times[1] => self.begin(Phase::Rebind, now, random),
            Phase::Told if now >= self.times[0] => self.begin(Phase::Ask, now, random),
            Phase::Request if self.tries >= REQUEST_TRIES && now >= self.next => {
                self.again(now, random)
            }
            Phase::Decline if self.tries >= DECLINE_TRIES && now >= self.next => {
                self.again(now, random);
                self.next = now + AFTER_DECLINE;
            }
            // the first second is over: the best offer so far
            Phase::Solicit if now >= self.next && self.server.is_some() => {
                self.begin(Phase::Request, now, random)
            }
            _ => {}
        }
        let (kind, first, longest) = self.phase.sends().filter(|_| now >= self.next)?;
        let longest = if longest == HOUR && self.longest != 0 { self.longest } else { longest };
        // twice the last waiting time, a tenth more or less by chance (RFC 8415 §15)
        let base = if self.wait == 0 { first } else { (2 * self.wait).min(longest) };
        let tenth = (base / 10).max(1);
        self.wait = base - tenth + random() % (2 * tenth);
        if self.phase == Phase::Solicit && self.tries == 0 {
            self.wait = base + random() % tenth;
        }
        self.next = now + self.wait;
        self.tries = self.tries.saturating_add(1);
        Some(self.message(kind, now))
    }

    fn again(&mut self, now: u64, random: &mut dyn FnMut() -> u64) {
        self.server = None;
        self.begin(Phase::Solicit, now, random);
    }

    fn identifier(&self) -> [u8; 18] {
        let mut d = [0; 18];
        d[1] = 4; // a UUID (RFC 6355)
        d[2..].copy_from_slice(&self.id);
        d
    }

    fn message(&self, kind: u8, now: u64) -> Vec<u8> {
        let mut m = Vec::from([kind, self.xid[0], self.xid[1], self.xid[2]]);
        add(&mut m, OPT_CLIENT, &self.identifier());
        let server = self.server.as_ref();
        if let (Some(s), REQUEST | RENEW | DECLINE) = (server, kind) {
            add(&mut m, OPT_SERVER, &s.id);
        }
        let elapsed = match self.tries {
            0 | 1 => 0,
            _ => (now.saturating_sub(self.began) / 10).min(0xffff) as u16,
        };
        add(&mut m, OPT_ELAPSED, &elapsed.to_be_bytes());
        if kind != ASK {
            let mut ia = Vec::from(IAID);
            ia.extend_from_slice(&[0; 8]);
            if let (Some(s), true) = (server, kind != SOLICIT) {
                let mut one = Vec::from(s.ip);
                one.extend_from_slice(&[0; 8]);
                add(&mut ia, OPT_ADDRESS, &one);
            }
            add(&mut m, OPT_IA, &ia);
        }
        if kind != DECLINE {
            let longest = if kind == ASK { OPT_ASK_MAX } else { OPT_SOL_MAX };
            let wishes = [OPT_DNS, OPT_REFRESH, longest];
            let wishes: Vec<u8> = wishes.iter().flat_map(|w| w.to_be_bytes()).collect();
            add(&mut m, OPT_WISHES, &wishes);
        }
        m
    }

    /// A message from a server.
    pub fn input(&mut self, m: &[u8], now: u64, random: &mut dyn FnMut() -> u64) -> News {
        let Some((head, options)) = m.split_first_chunk::<4>() else { return News::Nothing };
        if head[1..] != self.xid || self.tries == 0 {
            return News::Nothing;
        }
        let Some(a) = Answer::read(options, &self.identifier()) else { return News::Nothing };
        if let Some(s) = a.longest {
            self.longest = u64::from(s) * SECOND;
        }
        match (head[0], self.phase) {
            (ADVERTISE, Phase::Solicit) if a.lease.is_some() => {
                let had = self.server.as_ref().map(|s| s.preference);
                let better = had.is_none_or(|p| a.server.preference > p);
                let enough = a.server.preference == 255 || self.tries > 1;
                if better {
                    self.server = Some(a.server);
                }
                if enough {
                    self.next = now; // no other offer is waited for
                }
                News::Nothing
            }
            (REPLY, Phase::Request | Phase::Renew | Phase::Rebind) => self.replied(a, now, random),
            (REPLY, Phase::Ask) => {
                self.dns = a.dns;
                // a day, or what the server says (RFC 8415 §21.23: at least ten minutes)
                self.times[0] = from(now, a.refresh.unwrap_or(86400).max(600));
                self.phase = Phase::Told;
                News::Nothing
            }
            (REPLY, Phase::Decline) => {
                self.again(now, random);
                self.next = now + AFTER_DECLINE;
                News::Nothing
            }
            _ => News::Nothing,
        }
    }

    fn replied(&mut self, a: Answer, now: u64, random: &mut dyn FnMut() -> u64) -> News {
        let had = self.server.as_ref().map(|s| s.ip).filter(|_| self.phase != Phase::Request);
        let Some(l) = a.lease.filter(|_| !a.refused) else {
            if !a.refused && !a.ended {
                return News::Nothing; // says nothing about the address: the next answer
            }
            self.again(now, random);
            return had.map_or(News::Nothing, News::Gone);
        };
        // times the server leaves to the client (RFC 8415 §21.4): half and four fifths of the
        // preferred time
        let part = |t: u32, fifths: u64, of: u64| match t {
            0 if l.preferred == u32::MAX => u64::MAX,
            0 => now + u64::from(l.preferred) * SECOND * fifths / of,
            t => from(now, t),
        };
        let t1 = part(a.t1, 1, 2);
        self.times = [t1, part(a.t2, 4, 5).max(t1), from(now, l.valid)];
        self.server = Some(a.server);
        if !a.dns.is_empty() {
            self.dns = a.dns;
        }
        self.phase = Phase::Bound;
        News::Lease(l)
    }
}
