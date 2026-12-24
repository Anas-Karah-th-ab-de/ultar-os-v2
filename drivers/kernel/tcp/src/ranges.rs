//! Ranges of sequence numbers: in order, apart from each other, at most `N`, without allocation.
//!
//! What a receiver holds ahead of a gap ([`crate::report`]) and what a sender was told of it
//! ([`crate::loss`]) are the same thing seen from two sides. Sequence numbers wrap; every range
//! lies less than 2^31 above the base it is given with.

use crate::before;

/// `from` (inclusive) to `to` (exclusive), modulo 2^32: a block of the SACK option (RFC 2018 §3).
pub type Block = (u32, u32);

/// See the module text.
#[derive(Clone, Copy, Debug)]
pub struct Ranges<const N: usize> {
    r: [Block; N],
    n: usize,
}

impl<const N: usize> Default for Ranges<N> {
    fn default() -> Self {
        Ranges::new()
    }
}

/// Bytes in a block.
pub fn size(b: Block) -> u32 {
    b.1.wrapping_sub(b.0)
}

impl<const N: usize> Ranges<N> {
    pub const fn new() -> Self {
        Ranges { r: [(0, 0); N], n: 0 }
    }

    /// The ranges, the lowest first.
    pub fn all(&self) -> &[Block] {
        &self.r[..self.n]
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn clear(&mut self) {
        self.n = 0;
    }

    /// Bytes in all ranges.
    pub fn bytes(&self) -> u32 {
        self.all().iter().fold(0, |s, &b| s.saturating_add(size(b)))
    }

    /// The range that holds `seq`.
    pub fn find(&self, seq: u32) -> Option<Block> {
        self.all().iter().copied().find(|b| !before(seq, b.0) && before(seq, b.1))
    }

    /// Adds `b` (not empty, above `base`) and joins what overlaps or touches. Returns how many of
    /// its bytes are new; 0 also when there is no room for one range more.
    pub fn add(&mut self, base: u32, b: Block) -> u32 {
        let at = |x: u32| x.wrapping_sub(base);
        let (had, n) = (self.bytes(), self.n);
        let first = self.all().iter().position(|r| at(r.1) >= at(b.0)).unwrap_or(n);
        let touching = self.r[first..n].iter().take_while(|r| at(r.0) <= at(b.1)).count();
        if touching == 0 {
            if n == N {
                return 0;
            }
            self.r.copy_within(first..n, first + 1);
            self.r[first] = b;
            self.n += 1;
        } else {
            let (low, high) = (self.r[first], self.r[first + touching - 1]);
            let from = if at(low.0) < at(b.0) { low.0 } else { b.0 };
            let to = if at(high.1) > at(b.1) { high.1 } else { b.1 };
            self.r[first] = (from, to);
            self.r.copy_within(first + touching..n, first + 1);
            self.n -= touching - 1;
        }
        self.bytes() - had
    }

    /// Forgets everything below `to`.
    pub fn drop_below(&mut self, to: u32) {
        let gone = self.all().iter().take_while(|r| !before(to, r.1)).count();
        self.r.copy_within(gone..self.n, 0);
        self.n -= gone;
        if self.n > 0 && before(self.r[0].0, to) {
            self.r[0].0 = to;
        }
    }
}
