//! What clients cost while something runs for them (OFFEN-PLAN 7.9).
//!
//! The request limits ([`crate::ratelimit`]) count requests; a client that fetches one system
//! image after another needs few of them. Behind the reverse proxy every connection comes from the
//! proxy, so the connection table ([`crate::conntable`]) cannot tell clients apart, and a WebSocket
//! leaves that table once it is upgraded. Here every client (IPv4 address or IPv6 /64, as the
//! guard determined it) has three bounds of its own:
//!
//! * file transfers at the same time,
//! * WebSockets at the same time,
//! * bytes per second over all its transfers – and all clients together have one, too.
//!
//! A transfer that is one too many is refused (`rate_limited`); one that is too fast waits. The
//! table holds a client only while something runs for it: no address outlives its last transfer.

use crate::clock::Clock;
use crate::conntable::ConnTable;
use crate::counters::Counters;
use crate::error::ApiError;
use crate::ratelimit::ClientKey;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const MIB: u64 = 1024 * 1024;
/// When a client may ask again after a refused transfer or socket.
const AGAIN_SECS: u64 = 10;
/// Milliseconds of its rate a client gets at once.
const BURST_MS: u64 = 1000;

/// The bounds of one client and of all together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadConfig {
    /// File transfers one client may run at the same time.
    pub transfers_per_client: usize,
    /// WebSockets one client may hold at the same time.
    pub sockets_per_client: usize,
    /// Bytes per second for all transfers of one client (0: no bound).
    pub rate_per_client: u64,
    /// Bytes per second for all transfers of all clients (0: no bound).
    pub rate_total: u64,
}

impl Default for LoadConfig {
    fn default() -> Self {
        Self {
            transfers_per_client: 16,
            sockets_per_client: 256,
            rate_per_client: 50 * MIB,
            rate_total: 0,
        }
    }
}

/// Parses a count of transfers or sockets (1 to 100 000).
pub fn parse_count(text: &str) -> Option<usize> {
    let n = text.trim().parse::<usize>().ok()?;
    (1..=100_000).contains(&n).then_some(n)
}

/// Parses a rate in MiB per second, or with a trailing `K` in KiB per second (at most
/// 100 000 MiB/s; `0` means no bound).
pub fn parse_rate(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = match text.strip_suffix('K') {
        Some(kib) => (kib, 1024),
        None => (text, MIB),
    };
    let rate = number.parse::<u64>().ok()?.checked_mul(unit)?;
    (rate <= 100_000 * MIB).then_some(rate)
}

/// What a client holds a place for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A file on its way to the client.
    Transfer,
    /// An open WebSocket.
    Socket,
}

/// Bytes that may go out now, in thousandths of a byte so that refilling is exact.
#[derive(Debug, Clone, Copy)]
struct Line {
    units: i64,
    at_ms: u64,
}

impl Line {
    fn new(rate: u64, now: u64) -> Self {
        let units = i64::try_from(rate.saturating_mul(BURST_MS)).unwrap_or(i64::MAX);
        Self { units, at_ms: now }
    }

    /// Books `bytes` and says how many milliseconds they have to wait.
    fn book(&mut self, bytes: u64, rate: u64, now: u64) -> u64 {
        let clamp = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
        let gained = clamp(now.saturating_sub(self.at_ms).saturating_mul(rate));
        let full = clamp(rate.saturating_mul(BURST_MS));
        let units = self.units.saturating_add(gained).min(full);
        self.units = units.saturating_sub(clamp(bytes.saturating_mul(1000)));
        self.at_ms = now;
        self.units.min(0).unsigned_abs().div_ceil(rate.max(1))
    }
}

struct Client {
    transfers: usize,
    sockets: usize,
    line: Line,
}

struct Inner {
    clients: HashMap<ClientKey, Client>,
    all: Line,
}

/// The running load of the process.
pub struct Load {
    cfg: LoadConfig,
    clock: Arc<dyn Clock>,
    inner: Mutex<Inner>,
    /// The open connections.
    pub conns: Arc<ConnTable>,
    /// The answers, counted for the operator.
    pub counters: Counters,
}

/// The place of one running transfer or socket. Dropping it gives the place back.
pub struct Place {
    load: Arc<Load>,
    client: ClientKey,
    kind: Kind,
}

impl Load {
    /// No load yet, with the given bounds.
    pub fn new(cfg: LoadConfig, conns: ConnTable, clock: Arc<dyn Clock>) -> Self {
        let all = Line::new(cfg.rate_total, clock.now_millis());
        Self {
            cfg,
            inner: Mutex::new(Inner {
                clients: HashMap::new(),
                all,
            }),
            conns: Arc::new(conns),
            counters: Counters::new(clock.clone()),
            clock,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A place for one more transfer or socket of the client at `ip`; `rate_limited` when it
    /// already runs as many as it may.
    pub fn enter(self: &Arc<Self>, ip: IpAddr, kind: Kind) -> Result<Place, ApiError> {
        let (client, now) = (ClientKey::from_ip(ip), self.clock.now_millis());
        let mut inner = self.lock();
        let held = inner.clients.entry(client).or_insert_with(|| Client {
            transfers: 0,
            sockets: 0,
            line: Line::new(self.cfg.rate_per_client, now),
        });
        let (count, most) = match kind {
            Kind::Transfer => (&mut held.transfers, self.cfg.transfers_per_client),
            Kind::Socket => (&mut held.sockets, self.cfg.sockets_per_client),
        };
        if *count >= most {
            tracing::warn!(event = "client_full", kind = ?kind);
            return Err(ApiError::RateLimited {
                retry_after_secs: AGAIN_SECS,
            });
        }
        *count += 1;
        Ok(Place {
            load: self.clone(),
            client,
            kind,
        })
    }

    fn leave(&self, client: ClientKey, kind: Kind) {
        let mut inner = self.lock();
        let Some(held) = inner.clients.get_mut(&client) else {
            return;
        };
        match kind {
            Kind::Transfer => held.transfers -= 1,
            Kind::Socket => held.sockets -= 1,
        }
        if held.transfers + held.sockets == 0 {
            inner.clients.remove(&client);
        }
    }

    /// Books `bytes` for `client` and says how many milliseconds they have to wait.
    fn book(&self, client: ClientKey, bytes: u64) -> u64 {
        let now = self.clock.now_millis();
        let (own, total) = (self.cfg.rate_per_client, self.cfg.rate_total);
        let mut inner = self.lock();
        let held = inner.clients.get_mut(&client).filter(|_| own > 0);
        let alone = held.map_or(0, |c| c.line.book(bytes, own, now));
        let together = match total {
            0 => 0,
            rate => inner.all.book(bytes, rate, now),
        };
        alone.max(together)
    }

    /// Transfers and WebSockets that run now.
    pub fn running(&self) -> (usize, usize) {
        let inner = self.lock();
        let sum = |of: fn(&Client) -> usize| inner.clients.values().map(of).sum();
        (sum(|c| c.transfers), sum(|c| c.sockets))
    }
}

impl Place {
    /// Counts `bytes` read for the client and waits until they may go out.
    pub async fn send(&self, bytes: usize) {
        let bytes = bytes as u64;
        self.load.counters.sent(bytes);
        let wait = self.load.book(self.client, bytes);
        if wait > 0 {
            tokio::time::sleep(Duration::from_millis(wait)).await;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.load.leave(self.client, self.kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn load(cfg: LoadConfig) -> (Arc<Load>, Arc<ManualClock>) {
        let clock = Arc::new(ManualClock::new(5));
        let conns = ConnTable::new(16, 16, Vec::new());
        (Arc::new(Load::new(cfg, conns, clock.clone())), clock)
    }

    fn bounds(transfers: usize, sockets: usize) -> LoadConfig {
        LoadConfig {
            transfers_per_client: transfers,
            sockets_per_client: sockets,
            rate_per_client: 1000,
            rate_total: 0,
        }
    }

    #[test]
    fn one_client_gets_its_share_and_a_place_back_when_it_ends() {
        let (load, _) = load(bounds(2, 1));
        let a = load.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        let _b = load.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        let refused = load.enter(ip("192.0.2.1"), Kind::Transfer).err();
        assert_eq!(refused.map(|e| e.code()), Some("rate_limited"));
        let _socket = load.enter(ip("192.0.2.1"), Kind::Socket).unwrap();
        assert!(load.enter(ip("192.0.2.1"), Kind::Socket).is_err());
        let _other = load.enter(ip("192.0.2.2"), Kind::Transfer).unwrap();
        assert_eq!(load.running(), (3, 1));
        drop(a);
        assert!(load.enter(ip("192.0.2.1"), Kind::Transfer).is_ok());
    }

    #[test]
    fn a_whole_ipv6_prefix_is_one_client_and_nobody_is_kept() {
        let (load, _) = load(bounds(1, 1));
        let a = load.enter(ip("2001:db8::1"), Kind::Transfer).unwrap();
        assert!(load.enter(ip("2001:db8::2"), Kind::Transfer).is_err());
        assert!(load.enter(ip("2001:db8:0:1::2"), Kind::Transfer).is_ok());
        drop(a);
        assert_eq!(load.running(), (0, 0));
        assert!(load.lock().clients.is_empty());
    }

    #[test]
    fn the_first_second_is_free_then_the_rate_holds_over_all_transfers() {
        let (load, clock) = load(bounds(4, 1));
        let a = load.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        let b = load.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        assert_eq!(load.book(a.client, 1000), 0);
        assert_eq!(load.book(b.client, 500), 500, "the same line as a");
        assert_eq!(load.book(a.client, 500), 1000);
        clock.advance_millis(1000);
        assert_eq!(load.book(a.client, 100), 100);
        clock.advance_millis(60_000);
        assert_eq!(load.book(a.client, 1000), 0, "idle time saves one second");
        assert_eq!(load.book(a.client, 1), 1);
        let other = load.enter(ip("192.0.2.2"), Kind::Transfer).unwrap();
        assert_eq!(load.book(other.client, 1000), 0, "another client");
    }

    #[test]
    fn all_clients_together_have_a_rate_and_zero_means_none() {
        let mut cfg = bounds(4, 1);
        (cfg.rate_per_client, cfg.rate_total) = (0, 1000);
        let (together, _) = load(cfg);
        let a = together.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        let b = together.enter(ip("192.0.2.2"), Kind::Transfer).unwrap();
        assert_eq!(together.book(a.client, 1000), 0);
        assert_eq!(together.book(b.client, 250), 250);
        cfg.rate_total = 0;
        let (free, _) = load(cfg);
        let a = free.enter(ip("192.0.2.1"), Kind::Transfer).unwrap();
        assert_eq!(free.book(a.client, u64::MAX), 0);
    }

    #[test]
    fn bounds_from_text() {
        assert_eq!(parse_count(" 16 "), Some(16));
        for bad in ["0", "-1", "x", "", "100001"] {
            assert_eq!(parse_count(bad), None, "{bad}");
        }
        assert_eq!(parse_rate("50"), Some(50 * MIB));
        assert_eq!(parse_rate("512K"), Some(512 * 1024));
        assert_eq!(parse_rate("0"), Some(0));
        for bad in ["", "K", "-1", "1.5", "5M", "100001", "99999999999999999999"] {
            assert_eq!(parse_rate(bad), None, "{bad}");
        }
    }
}
