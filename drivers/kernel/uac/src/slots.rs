//! Which isochronous packets are on their way: every packet has a slot, is queued again when it
//! ends, and none is queued twice. A controller tells the end of a packet in the order they were
//! queued; one it left out (missed service, xHCI 1.2 §4.10.3.2) may end without a word, and is
//! known by a later one that ended. "Ring empty" (§4.10.3.1) names no packet: whoever ended was
//! queued again before that word is read, so the ring is empty no more - except when nothing ended
//! since, or for [`Slots::quiet`] too long: then all are queued anew.

use alloc::vec::Vec;

/// The packets of one direction, `N` slots.
#[derive(Clone, Debug)]
pub struct Slots<const N: usize> {
    /// Address of the packet in each slot (0: none on its way), and its number in the row.
    at: [(u64, u64); N],
    next: u64,
    /// A packet ended since the ring was last reported empty.
    moves: bool,
    /// When the last one ended (µs of the caller's clock).
    since: u64,
}

impl<const N: usize> Slots<N> {
    /// No packet is on its way.
    pub const fn new() -> Self {
        Self {
            at: [(0, 0); N],
            next: 1,
            moves: false,
            since: 0,
        }
    }

    /// The packet of slot `i` was queued at address `trb`.
    pub fn queued(&mut self, i: usize, trb: u64) {
        self.at[i] = (trb, self.next);
        self.next += 1;
    }

    /// The packet at address `trb` ended at `now`: the slots to queue again, in their order - those of
    /// older packets that ended without a word, then its own. Empty: not one of these packets.
    pub fn ended(&mut self, trb: u64, now: u64) -> Vec<usize> {
        let Some(&(_, own)) = self.at.iter().find(|&&(t, _)| t == trb && t != 0) else {
            return Vec::new();
        };
        let mut free: Vec<usize> = (0..N)
            .filter(|&i| self.at[i].0 != 0 && self.at[i].1 <= own)
            .collect();
        free.sort_unstable_by_key(|&i| self.at[i].1);
        free.iter().for_each(|&i| self.at[i].0 = 0);
        (self.moves, self.since) = (true, now);
        free
    }

    /// The controller found the ring empty: whether every slot has to be queued anew. Else its
    /// packets are in the ring already, and the doorbell is enough.
    pub fn empty(&mut self) -> bool {
        !core::mem::take(&mut self.moves)
    }

    /// Whether no packet ended for `most` µs at `now`: every slot has to be queued anew (asked again,
    /// it waits as long again).
    pub fn quiet(&mut self, now: u64, most: u64) -> bool {
        if self.since == 0 {
            self.since = now;
        }
        let quiet = now.saturating_sub(self.since) > most;
        if quiet {
            self.since = now;
        }
        quiet
    }
}

impl<const N: usize> Default for Slots<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three packets at the addresses 16, 32, 48.
    fn three() -> Slots<3> {
        let mut s = Slots::new();
        (0..3).for_each(|i| s.queued(i, 16 * (i as u64 + 1)));
        s
    }

    #[test]
    fn a_packet_that_ended_is_queued_once() {
        let mut s = three();
        assert_eq!(s.ended(16, 1), [0]);
        assert_eq!(s.ended(16, 2), [], "its slot is free");
        s.queued(0, 64);
        assert_eq!(s.ended(32, 3), [1]);
        assert_eq!(s.ended(0, 4), [], "no address is none of them");
        assert_eq!(s.ended(999, 4), []);
    }

    #[test]
    fn packets_left_out_come_back_with_the_next_that_ends_in_their_order() {
        let mut s = three();
        assert_eq!(s.ended(48, 1), [0, 1, 2]);
        // slot 2 is the oldest now
        s.queued(2, 64);
        s.queued(0, 80);
        s.queued(1, 96);
        assert_eq!(s.ended(80, 2), [2, 0]);
        assert_eq!(s.ended(96, 3), [1]);
    }

    #[test]
    fn an_empty_ring_is_filled_only_when_nothing_ended_since() {
        let mut s = three();
        for (i, trb) in [(0, 16), (1, 32), (2, 48)] {
            assert_eq!(s.ended(trb, 1), [i]);
            s.queued(i, trb + 48);
        }
        assert!(!s.empty(), "all three are in the ring again");
        assert!(s.empty(), "and none of them ended");
        assert_eq!(s.ended(64, 2), [0]);
        assert!(!s.empty());
    }

    #[test]
    fn a_ring_that_fell_silent_is_filled_without_a_word_of_the_controller() {
        let mut s = three();
        assert!(!s.quiet(1_000, 500), "the first look starts the clock");
        assert!(!s.quiet(1_500, 500));
        assert!(s.quiet(1_501, 500));
        assert!(!s.quiet(1_502, 500), "once, then it waits again");
        s.ended(16, 5_000);
        assert!(!s.quiet(5_400, 500));
        assert!(s.quiet(5_501, 500));
    }
}
