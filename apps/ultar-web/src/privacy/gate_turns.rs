//! Whose turn it is at a device of the home network that serves one connection at a time.
//!
//! The small server in a printer, a switch or an old router often does: the next connection
//! waits without a word until the one before has ended. For every page it loads over TLS, WebKit
//! opens one more in store and asks nothing on it. When the device took that one first, the page
//! waited until the device lost patience, with `openssl s_server` for ever (found 25.12.2026).
//!
//! The gate of a device therefore looks after its tunnels. One on which the device says nothing
//! waits for its turn: another to the same port that is over makes room then, and the device goes
//! on with the one that waits. A tunnel is over when the device has spoken on it and it has been
//! quiet since: soon when nothing was ever asked on it, much later when something was, because a
//! slow device can pause within an answer, and never while an answer is due. (The engine opens
//! another one when it finds that the one it kept has ended.) What goes through a tunnel is
//! sealed. Its records say how long they are, and that is enough to tell a request.

use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a tunnel is quiet until it counts as …
#[derive(Clone, Copy, Debug)]
pub(super) struct Patience {
    /// … waiting for its turn: the device has not said a word on it.
    pub(super) waits: Duration,
    /// … over: nothing was asked on it.
    pub(super) in_store: Duration,
    /// … over: what was asked on it was answered.
    pub(super) used: Duration,
}

impl Default for Patience {
    fn default() -> Patience {
        Patience {
            waits: Duration::from_secs(1),
            in_store: Duration::from_secs(1),
            used: Duration::from_secs(15),
        }
    }
}

/// The longest record of application data that still belongs to a handshake: TLS 1.3 seals its
/// end like everything after it. A request of the engine is several times as long.
const HANDSHAKE_END: usize = 128;

/// The records the engine sends through a tunnel: their heads alone (RFC 8446, 5.1).
#[derive(Debug, Default)]
struct Records {
    head: [u8; 5],
    /// Bytes of the head that are there.
    have: usize,
    /// Bytes of the record that are still to come.
    left: usize,
}

impl Records {
    /// Takes the next bytes; `true` when a request is in them. What is no TLS counts as one.
    fn ask(&mut self, mut bytes: &[u8]) -> bool {
        let mut asks = false;
        while let Some((first, rest)) = bytes.split_first() {
            if self.left > 0 {
                let of_it = self.left.min(bytes.len());
                self.left -= of_it;
                bytes = &bytes[of_it..];
                continue;
            }
            self.head[self.have] = *first;
            self.have += 1;
            bytes = rest;
            if self.have == self.head.len() {
                self.have = 0;
                self.left = usize::from(u16::from_be_bytes([self.head[3], self.head[4]]));
                asks |= match self.head[0] {
                    // change of cipher, alert, handshake
                    20..=22 => false,
                    23 => self.left > HANDSHAKE_END,
                    _ => true,
                };
            }
        }
        asks
    }
}

/// What went through a tunnel so far.
#[derive(Debug)]
struct Said {
    /// When something did, last.
    at: Instant,
    /// The device has said something.
    heard: bool,
    /// The engine has asked for something, and the device has said nothing since.
    due: bool,
    /// The engine has asked for something at all.
    asked: bool,
    /// The gate has ended it.
    ended: bool,
    records: Records,
}

/// One tunnel to the device.
#[derive(Debug)]
struct Tunnel {
    port: u16,
    site: TcpStream,
    said: Mutex<Said>,
}

impl Tunnel {
    fn said(&self) -> MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Since when it has been quiet, if it is over.
    fn over(&self, patience: Patience) -> Option<Instant> {
        let said = self.said();
        let quiet = match said.asked {
            true => patience.used,
            false => patience.in_store,
        };
        let done = said.heard && !said.due && !said.ended;
        (done && said.at.elapsed() >= quiet).then_some(said.at)
    }
}

/// The tunnels through the gate of one device (clones are the same list).
#[derive(Clone, Debug, Default)]
pub(super) struct Turns {
    patience: Patience,
    running: Arc<Mutex<Vec<Arc<Tunnel>>>>,
}

impl Turns {
    #[cfg(test)]
    pub(super) fn with(patience: Patience) -> Turns {
        Turns {
            patience,
            ..Turns::default()
        }
    }

    fn running(&self) -> MutexGuard<'_, Vec<Arc<Tunnel>>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new tunnel to `port` of the device, over `site`. (`None`: nobody looks after it.)
    pub(super) fn enter(&self, port: u16, site: &TcpStream) -> Option<Turn> {
        let site = site.try_clone().ok()?;
        // (until the device says its first word: [`Turn::waits`] is called each time)
        site.set_read_timeout(Some(self.patience.waits)).ok()?;
        let said = Mutex::new(Said {
            at: Instant::now(),
            heard: false,
            due: false,
            asked: false,
            ended: false,
            records: Records::default(),
        });
        let tunnel = Arc::new(Tunnel { port, site, said });
        self.running().push(tunnel.clone());
        let turns = self.clone();
        Some(Turn { turns, tunnel })
    }
}

/// The place of one tunnel among the others, as long as it runs.
#[derive(Debug)]
pub(super) struct Turn {
    turns: Turns,
    tunnel: Arc<Tunnel>,
}

impl Turn {
    /// The engine sent `bytes`.
    pub(super) fn asks(&self, bytes: &[u8]) {
        let mut said = self.tunnel.said();
        said.at = Instant::now();
        if said.records.ask(bytes) {
            (said.asked, said.due) = (true, true);
        }
    }

    /// The device said something: it is the turn of this one, which may now be quiet for as long
    /// as it likes.
    pub(super) fn hears(&self) {
        let mut said = self.tunnel.said();
        (said.at, said.due) = (Instant::now(), false);
        if !std::mem::replace(&mut said.heard, true) {
            let _ = self.tunnel.site.set_read_timeout(None);
        }
    }

    /// The device has said nothing for a while: of the tunnels to the same port that are over the
    /// one that has been quiet the longest makes room.
    pub(super) fn waits(&self) {
        let running = self.turns.running();
        let others = running.iter().filter(|t| t.port == self.tunnel.port);
        let others = others.filter(|t| !Arc::ptr_eq(t, &self.tunnel));
        let over = others.filter_map(|t| Some((t.over(self.turns.patience)?, t)));
        if let Some((since, first)) = over.min_by_key(|(since, _)| *since) {
            first.said().ended = true;
            let _ = first.site.shutdown(Shutdown::Both);
            if super::tracing() {
                let (port, ms) = (first.port, since.elapsed().as_millis());
                let _ = writeln!(
                    std::io::stderr(),
                    "gate-trace: port {port}: one quiet for {ms} ms made room for the next"
                );
            }
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let gone = &self.tunnel;
        self.turns.running().retain(|t| !Arc::ptr_eq(t, gone));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{Ipv4Addr, TcpListener};

    /// The head of a record of `len` bytes and those bytes.
    fn record(kind: u8, len: u16) -> Vec<u8> {
        let mut record = vec![kind, 3, 3];
        record.extend(len.to_be_bytes());
        record.resize(5 + usize::from(len), 0);
        record
    }

    #[test]
    fn a_request_is_told_from_the_end_of_a_handshake() {
        let mut records = Records::default();
        assert!(!records.ask(&record(22, 512)), "the engine's hello");
        // TLS 1.2: the rest of the handshake; TLS 1.3: its end looks like data
        assert!(!records.ask(&[record(22, 262), record(20, 1), record(22, 40)].concat()));
        assert!(!records.ask(&[record(20, 1), record(23, 69)].concat()));
        // in pieces, as they come
        let request = record(23, 400);
        let asks: Vec<bool> = request.chunks(3).map(|part| records.ask(part)).collect();
        assert_eq!(asks.iter().filter(|asks| **asks).count(), 1);
        assert!(!records.ask(&record(21, 2)), "an alert");
        assert!(records.ask(&record(23, 200)));
        assert!(Records::default().ask(b"GET / HTTP/1.1\r\n"), "no TLS");
    }

    /// A tunnel to `port` and its other end.
    fn tunnel(turns: &Turns, port: u16) -> (Turn, TcpStream) {
        let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let site = TcpStream::connect(device.local_addr().unwrap()).unwrap();
        let other = device.accept().unwrap().0;
        let wait = Some(Duration::from_millis(300));
        other.set_read_timeout(wait).unwrap();
        (turns.enter(port, &site).unwrap(), other)
    }

    /// Whether the gate ended the tunnel with this other end.
    fn ended(other: &mut TcpStream) -> bool {
        matches!(other.read(&mut [0u8; 8]), Ok(0))
    }

    #[test]
    fn only_a_tunnel_to_the_same_port_that_is_over_makes_room() {
        let (short, long) = (Duration::from_millis(20), Duration::from_secs(60));
        let turns = Turns::with(Patience {
            waits: short,
            in_store: short,
            used: long,
        });
        let hello = record(22, 300);
        let (fresh, mut at_fresh) = tunnel(&turns, 443);
        let (elsewhere, mut at_elsewhere) = tunnel(&turns, 8443);
        let (busy, mut at_busy) = tunnel(&turns, 443);
        let (used, mut at_used) = tunnel(&turns, 443);
        fresh.asks(&hello);
        for turn in [&elsewhere, &busy, &used] {
            turn.asks(&hello);
            turn.hears();
        }
        busy.asks(&record(23, 400));
        used.asks(&record(23, 400));
        used.hears();
        let (store, mut at_store) = tunnel(&turns, 443);
        store.asks(&hello);
        store.hears();
        let (waits, _other) = tunnel(&turns, 443);
        std::thread::sleep(2 * short);
        waits.waits();
        assert!(ended(&mut at_store), "nothing was asked on it");
        waits.waits();
        let kept = [&mut at_fresh, &mut at_elsewhere, &mut at_busy, &mut at_used];
        assert!(kept.into_iter().all(|other| !ended(other)));
        drop(store);
        assert_eq!(turns.running().len(), 5);
    }
}
