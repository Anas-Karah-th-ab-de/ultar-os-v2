//! Congestion control: slow start and congestion avoidance (RFC 5681 §3.1) counting acknowledged
//! bytes (RFC 3465), fast retransmit after three duplicate acknowledgements (RFC 5681 §3.2) and
//! NewReno recovery (RFC 6582).
//!
//! The kernel asks [`Congestion::limit`] how much may be in flight, and reports every
//! acknowledgement and timeout. An answer [`Act::Resend`] means: send the oldest unacknowledged
//! segment again now.

use crate::{before, MSS};

/// Initial window: ten segments (RFC 6928).
pub const INITIAL: u32 = 10 * MSS;

/// What the caller does after reporting an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// send the oldest unacknowledged segment again
    Resend,
}

/// How a recovery started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cause {
    /// three duplicate acknowledgements: the window was halved, it stays there afterwards
    Duplicates,
    /// a retransmission timeout: the window restarted at one segment and grows again
    Timeout,
}

/// The congestion state of one connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Congestion {
    /// congestion window: bytes the path is believed to take in flight
    pub cwnd: u32,
    /// slow start threshold
    pub ssthresh: u32,
    /// duplicate acknowledgements in a row
    duplicates: u8,
    /// in recovery until the acknowledgements reach this sequence number (`snd_nxt` when the loss
    /// was noticed), and why it started
    recovery: Option<(u32, Cause)>,
    /// largest window: the send buffer of the connection
    pub(crate) max: u32,
}

impl Congestion {
    /// A new connection whose send buffer holds `max` bytes.
    pub fn new(max: u32) -> Congestion {
        let max = max.max(MSS);
        Congestion {
            cwnd: INITIAL.min(max),
            ssthresh: max,
            duplicates: 0,
            recovery: None,
            max,
        }
    }

    /// Bytes that may be in flight: the congestion window, the peer's window (`peer`, in bytes)
    /// and the send buffer, whichever is smallest.
    pub fn limit(&self, peer: u32) -> u32 {
        self.cwnd.min(peer).min(self.max)
    }

    /// Whether a recovery is running.
    pub fn recovering(&self) -> bool {
        self.recovery.is_some()
    }

    /// `acked` bytes were acknowledged for the first time; `una` is the oldest unacknowledged
    /// sequence number now.
    pub fn acked(&mut self, acked: u32, una: u32) -> Act {
        self.duplicates = 0;
        if let Some((end, cause)) = self.recovery {
            if before(una, end) {
                // a partial acknowledgement (RFC 6582 §3.2 step 5): the next hole goes out now
                if cause == Cause::Timeout {
                    self.grow(acked);
                }
                return Act::Resend;
            }
            self.recovery = None;
            if cause == Cause::Duplicates {
                // full acknowledgement: the window deflates to the threshold (step 3)
                self.cwnd = self.ssthresh;
                return Act::Nothing;
            }
        }
        self.grow(acked);
        Act::Nothing
    }

    /// Slow start below the threshold (at most two segments per acknowledgement, RFC 3465 L = 2),
    /// above it one segment per window of acknowledged bytes.
    fn grow(&mut self, acked: u32) {
        let add = if self.cwnd < self.ssthresh {
            acked.min(2 * MSS)
        } else {
            ((MSS as u64 * acked as u64) / self.cwnd.max(1) as u64).max(1) as u32
        };
        self.cwnd = self.cwnd.saturating_add(add).min(self.max);
    }

    /// A duplicate acknowledgement (RFC 5681 §2: no data, no SYN/FIN, nothing new acknowledged,
    /// same window, data in flight). `flight`: bytes in flight; `nxt`: `snd_nxt`.
    pub fn duplicate(&mut self, flight: u32, nxt: u32) -> Act {
        if self.recovery.is_some() {
            return Act::Nothing;
        }
        self.duplicates = self.duplicates.saturating_add(1);
        if self.duplicates != 3 {
            return Act::Nothing;
        }
        self.lost(flight, nxt)
    }

    /// The oldest segment is lost: three duplicates say so, or the receiver's report (RFC 6675 §5
    /// (4)). The window is halved once per recovery.
    pub fn lost(&mut self, flight: u32, nxt: u32) -> Act {
        if self.recovery.is_some() {
            return Act::Nothing;
        }
        self.ssthresh = half(flight);
        self.cwnd = self.ssthresh;
        self.recovery = Some((nxt, Cause::Duplicates));
        Act::Resend
    }

    /// The repetition was lost as well: a second sign of congestion, the window is halved again
    /// (RFC 5681 §4.3).
    pub fn lost_again(&mut self, nxt: u32) {
        self.ssthresh = half(self.cwnd);
        self.cwnd = self.cwnd.min(self.ssthresh);
        self.recovery = Some((nxt, Cause::Duplicates));
    }

    /// Whether the recovery that runs began with a timeout.
    pub fn timed_out(&self) -> bool {
        matches!(self.recovery, Some((_, Cause::Timeout)))
    }

    /// The retransmission timer ran out (the caller sends the oldest segment again itself).
    /// `flight`: bytes in flight; `nxt`: `snd_nxt`.
    pub fn timeout(&mut self, flight: u32, nxt: u32) {
        // RFC 5681 (4): a second timeout of the same data keeps the threshold of the first
        if !self.timed_out() {
            self.ssthresh = half(flight);
        }
        self.cwnd = MSS;
        self.duplicates = 0;
        self.recovery = Some((nxt, Cause::Timeout));
    }

    /// A router said that the segments in flight were too large (RFC 1191 §6.5; the caller sends the
    /// oldest again, smaller): everything up to `nxt` is lost, each acknowledgement brings the next piece.
    /// That is no sign of congestion, the window stays.
    pub fn too_big(&mut self, nxt: u32) {
        self.duplicates = 0;
        if self.recovery.is_none() {
            self.recovery = Some((nxt, Cause::Timeout));
        }
    }
}

/// Half the flight, at least two segments (RFC 5681 (4)).
fn half(flight: u32) -> u32 {
    (flight / 2).max(2 * MSS)
}
