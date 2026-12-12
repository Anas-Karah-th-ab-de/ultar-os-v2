//! The graphics chip's address space of one session: first-fit over a fixed window, page
//! aligned. The window stays below 2 GiB so that a 32-bit `mmap` offset (the address) never
//! turns negative.

pub const PAGE: u32 = 4096;
pub const BASE: u32 = 0x1000_0000;
pub const END: u32 = 0x7000_0000;

#[derive(Debug)]
pub struct VaSpace {
    /// Free ranges `(start, size)`, sorted by start and never touching.
    free: Vec<(u32, u32)>,
}

impl Default for VaSpace {
    fn default() -> Self {
        Self {
            free: vec![(BASE, END - BASE)],
        }
    }
}

pub fn page_align(size: u32) -> Option<u32> {
    size.checked_add(PAGE - 1).map(|s| s & !(PAGE - 1))
}

impl VaSpace {
    pub fn alloc(&mut self, size: u32) -> Option<u32> {
        let size = page_align(size).filter(|s| *s > 0)?;
        let i = self.free.iter().position(|&(_, s)| s >= size)?;
        let (start, have) = self.free[i];
        if have == size {
            self.free.remove(i);
        } else {
            self.free[i] = (start + size, have - size);
        }
        Some(start)
    }

    pub fn release(&mut self, start: u32, size: u32) {
        let Some(size) = page_align(size) else { return };
        let i = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(i, (start, size));
        // Merge with the next, then with the previous range.
        if i + 1 < self.free.len() && start + size == self.free[i + 1].0 {
            self.free[i].1 += self.free[i + 1].1;
            self.free.remove(i + 1);
        }
        if i > 0 && self.free[i - 1].0 + self.free[i - 1].1 == start {
            self.free[i - 1].1 += self.free[i].1;
            self.free.remove(i);
        }
    }

    pub fn free_bytes(&self) -> u64 {
        self.free.iter().map(|&(_, s)| u64::from(s)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocations_are_page_aligned_and_inside_the_window() {
        let mut v = VaSpace::default();
        let a = v.alloc(1).unwrap();
        let b = v.alloc(5000).unwrap();
        assert_eq!(a, BASE);
        assert_eq!(b, BASE + PAGE);
        assert_eq!(v.alloc(0), None);
        assert!(v.alloc(END - BASE).is_none());
    }

    #[test]
    fn released_ranges_merge_back_into_one() {
        let mut v = VaSpace::default();
        let total = v.free_bytes();
        let a = v.alloc(PAGE).unwrap();
        let b = v.alloc(3 * PAGE).unwrap();
        let c = v.alloc(PAGE).unwrap();
        v.release(b, 3 * PAGE);
        assert_eq!(v.alloc(2 * PAGE), Some(b));
        v.release(b, 2 * PAGE);
        v.release(a, PAGE);
        v.release(c, PAGE);
        assert_eq!(v.free_bytes(), total);
        assert_eq!(v.free.len(), 1);
    }
}
