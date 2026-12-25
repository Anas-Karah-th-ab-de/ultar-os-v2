//! What a receiver tells about the data it holds ahead of a gap (RFC 2018 §4, RFC 2883).

use crate::options::MAX_BLOCKS;
use crate::ranges::{Block, Ranges};

/// Ranges ahead of the gap that are told apart; beyond that a range is kept but not reported (the
/// peer repeats it).
const HELD: usize = 128;

/// The ranges held ahead of a gap, and which of them changed last.
#[derive(Clone, Copy, Debug, Default)]
pub struct Report {
    held: Ranges<HELD>,
    /// where the segments that came last began, the latest first
    recent: [Option<u32>; MAX_BLOCKS],
    /// a segment that came twice: said once, in the next acknowledgement (D-SACK)
    twice: Option<Block>,
}

impl Report {
    /// The segment `b` ahead of `nxt`, the next byte in order, was kept.
    pub fn kept(&mut self, nxt: u32, b: Block) {
        self.held.add(nxt, b);
        self.recent.rotate_right(1);
        self.recent[0] = Some(b.0);
    }

    /// The bytes `b` came although they were here already.
    pub fn twice(&mut self, b: Block) {
        self.twice = Some(b);
    }

    /// Everything below `nxt` is in the stream now.
    pub fn upto(&mut self, nxt: u32) {
        self.held.drop_below(nxt);
    }

    /// The blocks of the next acknowledgement: first what came twice, else the range the last
    /// segment fell into, then the others by when they changed (each is told several times, so a
    /// lost acknowledgement loses nothing), then the rest.
    pub fn blocks(&mut self, out: &mut [Block; MAX_BLOCKS]) -> usize {
        let twice = self.twice.take();
        let latest = self.recent.iter().flatten().filter_map(|&s| self.held.find(s));
        let mut n = 0;
        for b in twice.into_iter().chain(latest).chain(self.held.all().iter().copied()) {
            if n == MAX_BLOCKS {
                break;
            }
            if !out[..n].contains(&b) {
                out[n] = b;
                n += 1;
            }
        }
        n
    }

    /// Whether there is anything to tell.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty() && self.twice.is_none()
    }
}
