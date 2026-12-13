//! NPU addresses of one range, handed out and taken back (buffers of programs come and go:
//! models are loaded and dropped). First fit over a sorted list of free pieces; neighbours
//! merge when a piece comes back.

use crate::ident::Range;
use crate::mem::PAGE;
use crate::{Error, Result};
use alloc::vec::Vec;

/// The free pieces of one address range.
pub struct Space {
    range: Range,
    /// Free pieces (start, end), sorted, never touching each other.
    free: Vec<(u64, u64)>,
}

impl Space {
    /// All of `range` free.
    pub fn new(range: Range) -> Space {
        Space {
            range,
            free: alloc::vec![(range.start, range.end)],
        }
    }

    /// The range.
    pub fn range(&self) -> Range {
        self.range
    }

    /// Bytes not handed out.
    pub fn free_bytes(&self) -> u64 {
        self.free.iter().map(|f| f.1 - f.0).sum()
    }

    /// `pages` pages of address space; their first address.
    pub fn take(&mut self, pages: u64) -> Result<u64> {
        let size = pages
            .checked_mul(PAGE)
            .filter(|s| *s != 0)
            .ok_or(Error::Invalid("empty or huge buffer"))?;
        let i = self
            .free
            .iter()
            .position(|f| f.1 - f.0 >= size)
            .ok_or(Error::Invalid("NPU address range exhausted"))?;
        let va = self.free[i].0;
        if self.free[i].1 - va == size {
            self.free.remove(i);
        } else {
            self.free[i].0 = va + size;
        }
        Ok(va)
    }

    /// Gives `pages` pages at `va` back (they came from [`Space::take`]).
    pub fn give(&mut self, va: u64, pages: u64) {
        let end = va + pages * PAGE;
        if !self.range.holds(va, pages * PAGE) || self.free.iter().any(|f| va < f.1 && f.0 < end) {
            return; // not ours, or free already
        }
        let i = self.free.partition_point(|f| f.0 < va);
        self.free.insert(i, (va, end));
        if i + 1 < self.free.len() && self.free[i].1 == self.free[i + 1].0 {
            self.free[i].1 = self.free[i + 1].1;
            self.free.remove(i + 1);
        }
        if i > 0 && self.free[i - 1].1 == self.free[i].0 {
            self.free[i - 1].1 = self.free[i].1;
            self.free.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space() -> Space {
        Space::new(Range {
            start: 0x1000_0000,
            end: 0x1000_0000 + 16 * PAGE,
        })
    }

    #[test]
    fn first_fit_and_merge() {
        let mut s = space();
        let a = s.take(4).unwrap();
        let b = s.take(4).unwrap();
        let c = s.take(8).unwrap();
        assert_eq!((a, b, c), (0x1000_0000, 0x1000_4000, 0x1000_8000));
        assert!(s.take(1).is_err());
        s.give(b, 4);
        assert_eq!(s.take(2).unwrap(), b);
        s.give(a, 4);
        s.give(b, 2);
        s.give(c, 8);
        assert_eq!(s.free, alloc::vec![(0x1000_0000, 0x1000_0000 + 16 * PAGE)]);
    }

    #[test]
    fn refuses_nonsense() {
        let mut s = space();
        assert!(s.take(0).is_err());
        assert!(s.take(u64::MAX).is_err());
        let a = s.take(2).unwrap();
        s.give(a, 2);
        s.give(a, 2); // twice: ignored
        s.give(0x9999_0000, 1); // foreign: ignored
        assert_eq!(s.free_bytes(), 16 * PAGE);
    }
}
