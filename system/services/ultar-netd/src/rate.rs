//! How fast the internet behind a network is (OFFEN-PLAN 8.2a). Known from what is loaded anyway:
//! no test download, no traffic of its own – on a metered network nothing else would do.
//!
//! A download that runs evenly says how much came, not how much could have come: the other side may
//! be the slow one. The line is the slow one when at the same time everybody else on it has to
//! wait: a connection to the check's host then takes clearly longer than on a quiet line. Only such
//! a rate counts as what the line gives; a faster one seen later takes its place, and after a day it
//! is forgotten. Two cards behind the same router share the line, so also its rate.

use std::time::Duration;
use ultar_bus::messages::net::{NetworkId, NetworkRate};

/// Bytes are looked at this far apart at least (the service looks every three seconds, and more
/// often when something changes).
const WINDOW_MS: u64 = 2_500;
/// So many windows in a row within a fifth of each other are an even download …
const EVEN: usize = 3;
/// … if it is worth one (kbit/s).
const LEAST: u64 = 1_000;
/// Below this the line is quiet (kbit/s).
const QUIET: u64 = 200;
/// A connection that takes this much longer than on a quiet line had to wait.
const WAITS: Duration = Duration::from_millis(20);
/// So long a rate is believed.
const KEEP_MS: u64 = 24 * 3_600_000;
/// Most networks remembered.
const MOST: usize = 32;

struct Known {
    network: NetworkId,
    kbit: u64,
    at: u64,
}

/// What the check says about the time a connection takes, and how often it said so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Timing {
    /// The time of the last one.
    pub took: Option<Duration>,
    /// Its number.
    pub number: u64,
}

/// The rates, and the measuring of the network in use.
#[derive(Default)]
pub struct Rates {
    known: Vec<Known>,
    /// Whose bytes are counted.
    now: Option<NetworkId>,
    last: Option<(u64, u64)>,
    windows: Vec<u64>,
    /// Time of a connection on the quiet line.
    quiet: Option<Duration>,
    /// The last timing looked at.
    seen: u64,
}

impl Rates {
    /// The network in use is `network`, `received` bytes came over it so far. Whether a connection
    /// is to be timed now: the download is even, the answer decides whether it fills the line.
    pub fn look(&mut self, network: &NetworkId, received: u64, timing: Timing, now: u64) -> bool {
        if self.now.as_ref() != Some(network) {
            *self = Rates {
                known: std::mem::take(&mut self.known),
                now: Some(network.clone()),
                seen: timing.number,
                ..Rates::default()
            };
        }
        self.known.retain(|k| now.saturating_sub(k.at) < KEEP_MS);
        let news = timing.number != self.seen;
        if let (true, Some(took)) = (news, timing.took) {
            self.timed(took, now);
        }
        self.seen = timing.number;
        let Some((at, had)) = self.last else {
            self.last = Some((now, received));
            return false;
        };
        let ms = now.saturating_sub(at);
        if ms < WINDOW_MS {
            return false;
        }
        self.last = Some((now, received));
        // (a counter that begins anew: the card was plugged in again)
        let kbit = received.saturating_sub(had) * 8 / ms;
        self.windows.push(kbit);
        if self.windows.len() > EVEN {
            self.windows.remove(0);
        }
        self.outrun(kbit, now);
        self.even().is_some()
    }

    /// The rate of an even download (kbit/s).
    fn even(&self) -> Option<u64> {
        let least = *self.windows.iter().min()?;
        let most = *self.windows.iter().max()?;
        let even = self.windows.len() == EVEN && least >= LEAST && most - least <= most / 5;
        even.then(|| self.windows.iter().sum::<u64>() / EVEN as u64)
    }

    /// A connection took so long.
    fn timed(&mut self, took: Duration, now: u64) {
        if self.windows.last().is_none_or(|k| *k < QUIET) {
            // the shortest one; upwards only slowly (another way through the net)
            let up = self.quiet.map_or(took, |q| q + q / 8);
            self.quiet = Some(took.min(up));
        } else if let (Some(quiet), Some(kbit)) = (self.quiet, self.even()) {
            if took >= quiet + WAITS.max(quiet / 2) {
                self.note(kbit, now);
            }
        }
    }

    /// More came than was thought possible.
    fn outrun(&mut self, kbit: u64, now: u64) {
        let network = self.now.as_ref();
        let known = self.known.iter().find(|k| Some(&k.network) == network);
        if known.is_some_and(|k| kbit > k.kbit + k.kbit / 10) {
            self.note(kbit, now);
        }
    }

    fn note(&mut self, kbit: u64, at: u64) {
        let Some(network) = self.now.clone() else {
            return;
        };
        self.known.retain(|k| k.network != network);
        if self.known.len() >= MOST {
            self.known.remove(0);
        }
        self.known.push(Known { network, kbit, at });
    }

    /// The rate of `network` in Mbit/s.
    pub fn of(&self, network: &NetworkId) -> Option<u32> {
        let k = self.known.iter().find(|k| k.network == *network)?;
        u32::try_from(k.kbit.div_ceil(1_000)).ok()
    }

    /// All of them (`net.rates`).
    pub fn all(&self) -> Vec<NetworkRate> {
        let one = |k: &Known| NetworkRate {
            network: k.network.clone(),
            kbit: u32::try_from(k.kbit).unwrap_or(u32::MAX),
        };
        self.known.iter().map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> NetworkId {
        NetworkId::Wifi("Zuhause".into())
    }

    /// A line that gives `line` kbit/s at most; the other side sends `server` kbit/s at most.
    struct Line {
        rates: Rates,
        network: NetworkId,
        bytes: u64,
        now: u64,
        timing: Timing,
        line: u64,
    }

    impl Line {
        fn of(line: u64) -> Line {
            Line {
                rates: Rates::default(),
                network: home(),
                bytes: 0,
                now: 0,
                timing: Timing::default(),
                line,
            }
        }

        /// `looks` looks three seconds apart, a check every twentieth time or when asked for.
        fn run(&mut self, looks: u64, server: u64) {
            for i in 0..looks {
                self.now += 3_000;
                self.bytes += server.min(self.line) * 3_000 / 8;
                let ask = self
                    .rates
                    .look(&self.network, self.bytes, self.timing, self.now);
                if ask || i % 20 == 0 {
                    let full = server >= self.line;
                    self.timing.took = Some(Duration::from_millis(if full { 95 } else { 18 }));
                    self.timing.number += 1;
                }
            }
        }
    }

    #[test]
    fn a_full_line_is_known_by_the_waiting_of_the_others() {
        let mut l = Line::of(16_000);
        l.run(3, 0);
        assert_eq!(l.rates.of(&home()), None, "quiet: nothing is known");
        l.run(8, 90_000);
        assert_eq!(l.rates.of(&home()), Some(16));
        assert_eq!(l.rates.all()[0].kbit, 16_000);
        // the line became faster
        l.line = 50_000;
        l.run(2, 90_000);
        assert_eq!(l.rates.of(&home()), Some(50));
        // a day later nobody knows
        l.now += KEEP_MS;
        l.run(1, 0);
        assert_eq!(l.rates.of(&home()), None);
    }

    #[test]
    fn a_slow_server_says_nothing_about_the_line() {
        let mut l = Line::of(100_000);
        l.run(3, 0);
        l.run(30, 5_000);
        assert_eq!(l.rates.of(&home()), None);
        // nor does a download that comes and goes, however full the line is at times
        for _ in 0..10 {
            l.run(1, 200_000);
            l.run(1, 0);
        }
        assert_eq!(l.rates.of(&home()), None);
    }

    #[test]
    fn without_a_quiet_moment_before_nothing_is_said() {
        let mut l = Line::of(16_000);
        l.run(10, 90_000);
        assert_eq!(
            l.rates.of(&home()),
            None,
            "busy from the beginning: how long is long?"
        );
        l.run(25, 0);
        l.run(8, 90_000);
        assert_eq!(l.rates.of(&home()), Some(16));
    }

    #[test]
    fn each_network_has_its_own_and_the_list_is_bounded() {
        let mut l = Line::of(16_000);
        l.run(12, 0);
        l.run(8, 90_000);
        l.network = NetworkId::Wired("eth0".into());
        l.line = 300_000;
        l.run(12, 0);
        l.run(8, 900_000);
        assert_eq!(
            l.rates.of(&home()),
            Some(16),
            "kept while another is in use"
        );
        assert_eq!(l.rates.of(&l.network), Some(300));
        for i in 0..MOST + 5 {
            l.rates.now = Some(NetworkId::Wifi(format!("n{i}")));
            l.rates.note(1, l.now);
        }
        assert_eq!(l.rates.all().len(), MOST);
    }
}
