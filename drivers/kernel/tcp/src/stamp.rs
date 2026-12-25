//! Timestamps (RFC 7323 §3–§5) and the round-trip time (RFC 6298).
//!
//! Every segment of a connection whose two SYNs carried the option says when it was sent and which
//! time of the peer it answers. That measures the round trip on every acknowledgement, also of
//! repeated segments, and tells a segment from an old round of the sequence numbers apart from a
//! new one (PAWS): at 10 Gbit/s they wrap after 3.4 s.

use crate::before;
use crate::options::Stamp;

/// After this long without a segment the last time heard says nothing any more (RFC 7323 §5.5).
const STALE_MS: u64 = 24 * 24 * 3600 * 1000;
/// Longest round trip that is believed.
const LONGEST_MS: u32 = 60_000;

/// The clocks of one connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamps {
    /// added to our clock: secret and another one for each peer, so that nobody reads how long this
    /// device runs (RFC 7323 §7.1)
    offset: u32,
    /// the peer's time to echo (`TS.Recent`) and when we heard it
    recent: u32,
    heard: u64,
}

impl Stamps {
    /// `offset`: what our clock starts from for this peer.
    pub fn new(offset: u32) -> Stamps {
        Stamps { offset, recent: 0, heard: 0 }
    }

    /// The peer's SYN carried `value`.
    pub fn start(&mut self, value: u32, now: u64) {
        (self.recent, self.heard) = (value, now);
    }

    fn clock(&self, now: u64) -> u32 {
        (now as u32).wrapping_add(self.offset)
    }

    /// The option of a segment sent at `now` (ms).
    pub fn out(&self, now: u64) -> Stamp {
        Stamp { value: self.clock(now), echo: self.recent }
    }

    /// Whether a segment with `value` is older than what was heard already: it is dropped (PAWS,
    /// RFC 7323 §5.3 R1).
    pub fn old(&self, value: u32, now: u64) -> bool {
        before(value, self.recent) && now.saturating_sub(self.heard) < STALE_MS
    }

    /// A segment from `seq` to `end` with `value` came; `told`: up to where we acknowledged last.
    /// The time of the first segment not acknowledged yet is the one to echo (R3): a delayed
    /// acknowledgement counts into the round trip. One that ends before `told` lies outside the
    /// window and says nothing (R2): otherwise anybody who knows the ports of a connection stopped
    /// it with one forged segment, whose time far ahead made every real one an old one.
    pub fn take(&mut self, value: u32, (seq, end): (u32, u32), told: u32, now: u64) {
        if !self.old(value, now) && !before(told, seq) && !before(end, told) {
            (self.recent, self.heard) = (value, now);
        }
    }

    /// The round trip in ms that `echo` measures; `None`: it is none of our times.
    pub fn round_trip(&self, echo: u32, now: u64) -> Option<u32> {
        Some(self.clock(now).wrapping_sub(echo)).filter(|&ms| ms <= LONGEST_MS)
    }
}

/// Bounds of the retransmission timeout in ms (the lower one: what the stack always used).
pub const RTO_MIN: u64 = 400;
pub const RTO_MAX: u64 = 3_000;

/// Parts of a millisecond the estimate is kept in.
const PARTS: i64 = 256;

/// Smoothed round-trip time and its variation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoundTrip {
    /// both in 1/256 ms; 0: nothing measured yet
    smooth: i64,
    vary: i64,
}

impl RoundTrip {
    /// A round trip of `ms`; `per`: how many are measured in one round trip (RFC 7323 appendix G:
    /// each of many samples counts for less, so that the estimate remembers as long as with one).
    pub fn sample(&mut self, ms: u32, per: u32) {
        let (r, per) = (i64::from(ms.min(LONGEST_MS)) * PARTS, i64::from(per.max(1)));
        if self.smooth == 0 {
            (self.smooth, self.vary) = (r.max(1), r / 2);
            return;
        }
        self.vary += ((self.smooth - r).abs() - self.vary) / (4 * per);
        self.smooth = (self.smooth + (r - self.smooth) / (8 * per)).max(1);
    }

    /// The smoothed round trip in ms (0: nothing measured yet).
    pub fn ms(&self) -> u32 {
        (self.smooth / PARTS) as u32
    }

    /// Time until the first repetition: SRTT + 4·RTTVAR (RFC 6298), never below the 400 ms the
    /// stack always used. A fixed 400 ms repeated every segment on a path with a longer round trip,
    /// and each repetition shrank the congestion window to one segment (HW-9 T1: Tor relays abroad,
    /// Arti gives a link 5 s for TCP, TLS and the Tor handshake).
    pub fn timeout(&self) -> u64 {
        let rto = (self.smooth + 4 * self.vary.max(5 * PARTS)) / PARTS;
        rto.clamp(RTO_MIN as i64, RTO_MAX as i64) as u64
    }
}
