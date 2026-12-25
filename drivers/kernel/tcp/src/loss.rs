//! What is on its way and what of it has to go out again: loss recovery with the reports of the
//! receiver (RFC 6675 on RFC 2018), and for a peer that sends none NewReno (RFC 6582).
//!
//! Without reports a sender learns of one lost segment per round trip. With them it knows after one
//! round trip every hole, repeats exactly those, and counts how much is really on the path
//! ([`Loss::pipe`]) – so new data goes on meanwhile. [`Congestion`] says how much that may be; the
//! kernel asks [`Loss::next`] after every acknowledgement and timeout until it is empty.

use crate::before;
use crate::congestion::{Act, Congestion};
use crate::ranges::{size, Block, Ranges};

/// Reported ranges kept apart; a further one is not taken over and its bytes go out again
/// needlessly. A window of 1 MiB with every second segment lost (the overflow of a queue) has 360.
const REPORTED: usize = 128;
/// A hole counts as lost with this many ranges reported above it, or more than two segments' bytes
/// (RFC 6675 §4, DupThresh = 3): less may be segments that overtook each other.
const LOST_AFTER: usize = 3;

/// The data a sender has in flight: from the oldest byte not acknowledged up to the end (without a
/// FIN).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    pub una: u32,
    pub end: u32,
    /// payload of a full segment
    pub smss: u32,
}

impl Flight {
    fn bytes(&self) -> u32 {
        size((self.una, self.end))
    }

    /// The first segment.
    fn first(&self) -> u32 {
        self.una.wrapping_add(self.bytes().min(self.smss))
    }

    /// Whether `b` lies within, behind the oldest byte: what a report may say (RFC 2018 §8; not a
    /// D-SACK).
    fn has(&self, b: Block) -> bool {
        let (from, to) = (size((self.una, b.0)), size((self.una, b.1)));
        0 < from && from < to && to <= self.bytes()
    }

    /// `at`, or the oldest byte if the flight has left `at` behind or it was never set.
    fn within(&self, at: u32) -> u32 {
        if size((self.una, at)) > self.bytes() {
            self.una
        } else {
            at
        }
    }
}

/// Pieces that went out again while the data in flight ended at the same place.
#[derive(Clone, Copy, Debug, Default)]
struct Round {
    from: u32,
    to: u32,
    /// Where the data ended then. A repetition that arrived says that everything sent before it, up
    /// to here, arrived too or is lost; later data that arrived says the same of a repetition that
    /// did not.
    end: u32,
}

/// Rounds remembered; beyond that the last one stands for the later ones too.
const ROUNDS: usize = 16;

/// See the module text. The sequence numbers lie within the flight or count as its beginning
/// ([`Flight::within`]).
#[derive(Clone, Copy, Debug)]
pub struct Loss {
    pub cong: Congestion,
    /// the peer reports (both SYNs carried "SACK permitted")
    sack: bool,
    reported: Ranges<REPORTED>,
    /// every hole below went out again already
    repeated: u32,
    /// everything below counts as lost, whatever is reported above it
    lost_to: u32,
    rounds: [Round; ROUNDS],
    count: usize,
    /// the next repetition goes out at once, the others while the window has room
    at_once: bool,
    /// bytes that duplicate acknowledgements without a report say have left the path
    left: u32,
    /// where the last recovery of a peer without reports ended (RFC 6582 "recover")
    over: Option<u32>,
}

impl Loss {
    /// A new connection whose send buffer holds `max` bytes.
    pub fn new(max: u32) -> Loss {
        Loss {
            cong: Congestion::new(max),
            sack: false,
            reported: Ranges::new(),
            repeated: 0,
            lost_to: 0,
            rounds: [Round::default(); ROUNDS],
            count: 0,
            at_once: false,
            left: 0,
            over: None,
        }
    }

    /// Whether the peer reports what it holds: agreed in the handshake.
    pub fn agree(&mut self, sack: bool) {
        self.sack = sack;
    }

    /// Whether [`Self::agree`] said so.
    pub fn reports(&self) -> bool {
        self.sack
    }

    /// Sequence numbers the flight has left behind (or that were never set) stand at its beginning.
    fn settle(&mut self, f: &Flight) {
        for p in [&mut self.repeated, &mut self.lost_to] {
            *p = f.within(*p);
        }
        if self.repeated == f.una {
            self.count = 0;
        }
    }

    /// Calls `take` for each piece not reported, the lowest first, with whether it counts as lost.
    fn pieces(&self, f: &Flight, mut take: impl FnMut(Block, bool)) {
        let (mut above, mut ranges) = (self.reported.bytes(), self.reported.all().len());
        let (mut at, lost_to) = (f.una, f.within(self.lost_to));
        for r in self.reported.all().iter().copied().chain([(f.end, f.end)]) {
            let split = match before(at, lost_to) {
                true if before(lost_to, r.0) => lost_to,
                true => r.0,
                false => at,
            };
            if split != at {
                take((at, split), true);
            }
            if split != r.0 {
                take((split, r.0), ranges >= LOST_AFTER || above > 2 * f.smss);
            }
            at = r.1;
            above -= size(r);
            ranges = ranges.saturating_sub(1);
        }
    }

    /// Bytes believed to be on the path: sent, not reported, not lost, and what went out again.
    pub fn pipe(&self, f: &Flight) -> u32 {
        let (mut n, repeated) = (0, f.within(self.repeated));
        self.pieces(f, |b, lost| {
            if !lost {
                n += size(b);
            }
            if before(b.0, repeated) {
                n += size((b.0, if before(b.1, repeated) { b.1 } else { repeated }));
            }
        });
        n.saturating_sub(self.left)
    }

    /// Bytes of new data that may go out: what the congestion window leaves beside the path, and
    /// what the peer's window (`peer`) and the send buffer leave beside everything in flight.
    pub fn room(&self, f: &Flight, peer: u32) -> u32 {
        let space = peer.min(self.cong.max).saturating_sub(f.bytes());
        self.cong.cwnd.saturating_sub(self.pipe(f)).min(space)
    }

    /// The next piece to send again now, at most a segment; the kernel asks until there is none.
    pub fn next(&mut self, f: &Flight) -> Option<Block> {
        if !self.cong.recovering() {
            return None;
        }
        let (mut hole, repeated) = (None, f.within(self.repeated));
        self.pieces(f, |b, lost| {
            if lost && hole.is_none() && before(repeated, b.1) {
                hole = Some((if before(b.0, repeated) { repeated } else { b.0 }, b.1));
            }
        });
        let (from, to) = hole?;
        let len = size((from, to)).min(f.smss);
        if !self.at_once && self.cong.cwnd.saturating_sub(self.pipe(f)) < len {
            return None;
        }
        self.at_once = false;
        self.repeated = from.wrapping_add(len);
        self.note(Round { from, to: self.repeated, end: f.end });
        Some((from, self.repeated))
    }

    fn note(&mut self, r: Round) {
        match self.rounds[..self.count].last_mut() {
            Some(last) if last.end == r.end || self.count == ROUNDS => {
                (last.to, last.end) = (r.to, r.end);
            }
            _ => {
                self.rounds[self.count] = r;
                self.count += 1;
            }
        }
    }

    /// An acknowledgement came in; `f`: what is in flight after it, `acked`: bytes it acknowledged
    /// for the first time, `duplicate`: it is one by RFC 5681 §2, `blocks`: its report.
    pub fn ack(&mut self, f: &Flight, acked: u32, duplicate: bool, blocks: &[Block]) {
        // what the acknowledgement passed went out again then: everything sent before that has
        // arrived or is lost
        let rounds = &self.rounds[..self.count];
        let passed = rounds.iter().rev().find(|r| before(r.from, f.una));
        let arrived = passed.map(|r| r.end);
        self.settle(f);
        if acked > 0 {
            self.reported.drop_below(f.una);
        }
        let mut news = 0;
        if self.sack {
            for &b in blocks.iter().filter(|&&b| f.has(b)) {
                news += self.reported.add(f.una, b);
            }
        }
        // a range that begins where the acknowledgement stops would have been acknowledged: the
        // peer threw away what it had reported (RFC 2018 §8 allows it) - nothing of it counts any
        // more
        if self.reported.all().first().is_some_and(|r| r.0 == f.una) {
            self.reported.clear();
            (self.repeated, self.count) = (f.una, 0);
        }
        if acked > 0 {
            self.advanced(f, acked, arrived);
        }
        if self.sack && !blocks.is_empty() {
            self.reported(f, news > 0);
        } else if acked == 0 && duplicate && self.over != Some(f.una) {
            // (what a recovery repeated needlessly comes back as duplicates of its end: no new
            // loss)
            self.left = (self.left + f.smss).min(f.bytes());
            if self.cong.duplicate(f.bytes(), f.end) == Act::Resend {
                self.start(f, f.first());
            }
        }
    }

    /// The oldest byte in flight is another one now.
    fn advanced(&mut self, f: &Flight, acked: u32, arrived: Option<u32>) {
        let was = self.cong.recovering();
        if self.cong.acked(acked, f.una) == Act::Nothing {
            (self.left, self.lost_to) = (0, f.una);
            if was && !self.sack {
                self.over = Some(f.una);
            }
            return;
        }
        // a partial acknowledgement (RFC 6582 §3.2 step 5): what it stops at was lost as well, if
        // it was sent before the repetition that just arrived and is not on its way again already
        self.left = (self.left + f.smss).saturating_sub(acked);
        if self.repeated == f.una && arrived.is_some_and(|end| before(f.una, end)) {
            self.at_once = true;
            if before(self.lost_to, f.first()) {
                self.lost_to = f.first();
            }
        }
    }

    /// The peer told what it holds; `news`: something of it for the first time.
    fn reported(&mut self, f: &Flight, news: bool) {
        let mut oldest = None;
        self.pieces(f, |_, lost| oldest = oldest.or(Some(lost)));
        let act = match oldest {
            Some(true) => self.cong.lost(f.bytes(), f.end),
            _ if news => self.cong.duplicate(f.bytes(), f.end),
            _ => Act::Nothing,
        };
        // (the recovery before may have repeated the piece already, although it was sent after that
        // one began)
        if act == Act::Resend && self.repeated == f.una {
            self.start(f, f.first());
        }
        self.lost_again(f);
    }

    /// Data sent after the oldest piece went out again has arrived, the piece itself has not: lost
    /// a second time. Without this only the timeout notices.
    fn lost_again(&mut self, f: &Flight) {
        let mut rounds = self.rounds[..self.count].iter();
        let Some(end) = rounds.find(|r| before(f.una, r.to)).map(|r| r.end) else {
            return;
        };
        let later = |r: &Block| if before(r.0, end) { size((end, r.1)) } else { size(*r) };
        let beyond: u32 = self.reported.all().iter().filter(|r| before(end, r.1)).map(later).sum();
        if beyond > 2 * f.smss {
            self.cong.lost_again(f.end);
            self.start(f, f.first());
        }
    }

    /// Repeating begins at the oldest byte; everything up to `lost_to` is lost.
    fn start(&mut self, f: &Flight, lost_to: u32) {
        (self.repeated, self.lost_to, self.count) = (f.una, lost_to, 0);
        self.at_once = true;
    }

    /// The retransmission timer ran out: everything not reported counts as lost. After a second one
    /// in a row nothing is believed any more, not even the reports.
    pub fn timeout(&mut self, f: &Flight) {
        self.settle(f);
        if self.cong.timed_out() {
            self.reported.clear();
        }
        self.cong.timeout(f.bytes(), f.end);
        self.left = 0;
        self.start(f, f.end);
    }

    /// A router said that the segments in flight were too large ([`Congestion::too_big`]): all go
    /// out again, smaller.
    pub fn too_big(&mut self, f: &Flight) {
        self.cong.too_big(f.end);
        self.start(f, f.end);
    }
}
