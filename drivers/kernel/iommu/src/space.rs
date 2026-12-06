//! Bookkeeping of what one domain maps: page ranges with a reference count each.
//!
//! A domain maps only the DMA buffers of its device (and the reserved regions the firmware names
//! for it). Two users can share a 4 KiB page – a reserved region and a buffer the allocator hands
//! out inside it, or two foreign buffers that start and end in the same page. So the domain keeps,
//! per page, how many users it has: [`Space::add`] says which pages became mapped (0 → 1, those
//! need a table entry), [`Space::remove`] which became unmapped (1 → 0, those lose their entry and
//! need an IOTLB invalidation before the memory may be reused).
//!
//! Pages are counted by number (`physical address >> 12`); ranges are inclusive.

use alloc::vec::Vec;

/// One run of pages with the same number of users.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Seg {
    first: u64,
    last: u64,
    refs: u32,
}

/// A range to be removed was not (wholly) mapped: the first page that is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotMapped(pub u64);

/// The pages one domain maps, with their number of users. Empty at the start.
#[derive(Clone, Debug, Default)]
pub struct Space {
    /// Sorted, apart; neighbours with the same count are merged.
    segs: Vec<Seg>,
}

/// The 4 KiB pages `(first, last)` (page numbers, inclusive) that hold the bytes
/// `phys..phys + len`; `None` for an empty buffer or one that runs past the address space.
pub fn span(phys: u64, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let end = phys.checked_add(len - 1)?;
    Some((phys >> 12, end >> 12))
}

/// The runs of 4 KiB pages `(first, last)` (page numbers, inclusive) behind a list of page
/// addresses, in list order, neighbours that follow each other in memory merged: what a driver
/// enters for a buffer whose pages it got as a list (a program's buffer). Bits below 4 KiB are
/// ignored.
pub fn runs_of(addrs: &[u64]) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    for &a in addrs {
        let p = a >> 12;
        match out.last_mut() {
            Some(r) if r.1.checked_add(1) == Some(p) => r.1 = p,
            _ => out.push((p, p)),
        }
    }
    out
}

impl Space {
    /// An empty space.
    pub const fn new() -> Self {
        Space { segs: Vec::new() }
    }

    /// Splits the segment that holds page `at` (if any) so that a segment starts at `at`.
    fn split(&mut self, at: u64) {
        if let Some(i) = self.segs.iter().position(|s| s.first < at && at <= s.last) {
            let s = self.segs[i];
            self.segs[i].last = at - 1;
            self.segs.insert(
                i + 1,
                Seg {
                    first: at,
                    last: s.last,
                    refs: s.refs,
                },
            );
        }
    }

    /// Merges neighbours with the same count and drops segments without users.
    fn tidy(&mut self) {
        self.segs.retain(|s| s.refs > 0);
        let mut out: Vec<Seg> = Vec::with_capacity(self.segs.len());
        for s in self.segs.drain(..) {
            match out.last_mut() {
                Some(p) if p.last.checked_add(1) == Some(s.first) && p.refs == s.refs => {
                    p.last = s.last
                }
                _ => out.push(s),
            }
        }
        self.segs = out;
    }

    /// Cuts the segments at the edges of `first..=last`, so each lies wholly in or out of it.
    fn cut(&mut self, first: u64, last: u64) {
        self.split(first);
        if let Some(next) = last.checked_add(1) {
            self.split(next);
        }
    }

    /// One more user for the pages `first..=last`. Returns the runs of pages that had none
    /// before (they need a table entry now), in ascending order. Empty when `last < first`.
    pub fn add(&mut self, first: u64, last: u64) -> Vec<(u64, u64)> {
        let mut fresh = Vec::new();
        if last < first {
            return fresh;
        }
        self.cut(first, last);
        let mut cur = Some(first);
        let mut new_segs = Vec::new();
        for s in self
            .segs
            .iter_mut()
            .filter(|s| s.first >= first && s.last <= last)
        {
            if let Some(c) = cur {
                if c < s.first {
                    fresh.push((c, s.first - 1));
                }
            }
            s.refs += 1;
            cur = s.last.checked_add(1).filter(|&n| n <= last);
        }
        if let Some(c) = cur {
            fresh.push((c, last));
        }
        for &(f, l) in &fresh {
            new_segs.push(Seg {
                first: f,
                last: l,
                refs: 1,
            });
        }
        self.segs.extend(new_segs);
        self.segs.sort_unstable_by_key(|s| s.first);
        self.tidy();
        fresh
    }

    /// One user less for the pages `first..=last`. Returns the runs of pages that have no user
    /// any more (their table entries must go, then the IOTLB be invalidated), in ascending order.
    /// When any page of the range has no user, nothing changes and the first such page is the
    /// error – a double free or a wrong length must not unmap somebody else's buffer.
    pub fn remove(&mut self, first: u64, last: u64) -> Result<Vec<(u64, u64)>, NotMapped> {
        if last < first {
            return Ok(Vec::new());
        }
        // whole range covered?
        let mut cur = first;
        for s in self
            .segs
            .iter()
            .filter(|s| s.last >= first && s.first <= last)
        {
            if s.first > cur {
                return Err(NotMapped(cur));
            }
            match s.last.checked_add(1) {
                Some(n) if n <= last => cur = cur.max(n),
                _ => return Ok(self.drop_users(first, last)),
            }
        }
        Err(NotMapped(cur))
    }

    fn drop_users(&mut self, first: u64, last: u64) -> Vec<(u64, u64)> {
        self.cut(first, last);
        let mut gone: Vec<(u64, u64)> = Vec::new();
        for s in self
            .segs
            .iter_mut()
            .filter(|s| s.first >= first && s.last <= last)
        {
            s.refs -= 1;
            if s.refs == 0 {
                match gone.last_mut() {
                    Some(g) if g.1 + 1 == s.first => g.1 = s.last,
                    _ => gone.push((s.first, s.last)),
                }
            }
        }
        self.tidy();
        gone
    }

    /// Users of page `page` (0: not mapped).
    pub fn refs(&self, page: u64) -> u32 {
        self.segs
            .iter()
            .find(|s| s.first <= page && page <= s.last)
            .map_or(0, |s| s.refs)
    }

    /// Number of mapped pages.
    pub fn pages(&self) -> u64 {
        self.segs.iter().map(|s| s.last - s.first + 1).sum()
    }

    /// The mapped pages as runs `(first, last, users)`, ascending; neighbours with the same
    /// number of users merged. What an owner must take out again when it ends (each run as often
    /// as it has users).
    pub fn segments(&self) -> Vec<(u64, u64, u32)> {
        self.segs
            .iter()
            .map(|s| (s.first, s.last, s.refs))
            .collect()
    }

    /// The mapped pages as runs `(first, last)`, ascending, neighbours merged.
    pub fn runs(&self) -> Vec<(u64, u64)> {
        let mut out: Vec<(u64, u64)> = Vec::new();
        for s in &self.segs {
            match out.last_mut() {
                Some(r) if r.1 + 1 == s.first => r.1 = s.last,
                _ => out.push((s.first, s.last)),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_covers_the_pages_of_a_buffer() {
        assert_eq!(span(0x1000, 0x1000), Some((1, 1)));
        assert_eq!(span(0x1fff, 2), Some((1, 2)));
        assert_eq!(span(0x1234, 0), None);
        assert_eq!(span(u64::MAX, 1), Some((u64::MAX >> 12, u64::MAX >> 12)));
        assert_eq!(span(u64::MAX, 2), None);
    }

    #[test]
    fn first_user_maps_last_user_unmaps() {
        let mut s = Space::new();
        assert_eq!(s.add(10, 12), vec![(10, 12)]);
        assert_eq!(s.pages(), 3);
        assert_eq!(s.remove(10, 12), Ok(vec![(10, 12)]));
        assert_eq!(s.pages(), 0);
        assert!(s.runs().is_empty());
    }

    #[test]
    fn shared_page_stays_until_its_last_user_goes() {
        let mut s = Space::new();
        assert_eq!(s.add(10, 12), vec![(10, 12)]);
        // a second buffer that shares page 12
        assert_eq!(s.add(12, 14), vec![(13, 14)]);
        assert_eq!(s.refs(12), 2);
        assert_eq!(s.remove(10, 12), Ok(vec![(10, 11)]));
        assert_eq!(s.refs(12), 1);
        assert_eq!(s.runs(), vec![(12, 14)]);
        assert_eq!(s.remove(12, 14), Ok(vec![(12, 14)]));
        assert_eq!(s.pages(), 0);
    }

    #[test]
    fn buffer_inside_a_reserved_region_maps_nothing_new() {
        let mut s = Space::new();
        assert_eq!(s.add(100, 199), vec![(100, 199)]); // RMRR, never removed
        assert!(s.add(150, 151).is_empty());
        assert_eq!(s.remove(150, 151), Ok(vec![]));
        assert_eq!(s.pages(), 100);
        assert_eq!(s.refs(150), 1);
    }

    #[test]
    fn add_fills_only_the_gaps() {
        let mut s = Space::new();
        s.add(5, 5);
        s.add(8, 9);
        assert_eq!(s.add(3, 11), vec![(3, 4), (6, 7), (10, 11)]);
        assert_eq!(s.refs(5), 2);
        assert_eq!(s.refs(6), 1);
        assert_eq!(s.runs(), vec![(3, 11)]);
    }

    #[test]
    fn double_free_and_wrong_length_change_nothing() {
        let mut s = Space::new();
        s.add(10, 11);
        assert_eq!(s.remove(10, 12), Err(NotMapped(12)));
        assert_eq!(s.remove(9, 11), Err(NotMapped(9)));
        assert_eq!(s.remove(20, 20), Err(NotMapped(20)));
        assert_eq!(s.pages(), 2);
        assert_eq!(s.remove(10, 11), Ok(vec![(10, 11)]));
        assert_eq!(s.remove(10, 11), Err(NotMapped(10)));
    }

    #[test]
    fn gap_in_the_middle_is_found() {
        let mut s = Space::new();
        s.add(1, 2);
        s.add(4, 5);
        assert_eq!(s.remove(1, 5), Err(NotMapped(3)));
        assert_eq!(s.pages(), 4);
    }

    #[test]
    fn end_of_the_address_space() {
        let top = u64::MAX >> 12;
        let mut s = Space::new();
        assert_eq!(s.add(top - 1, top), vec![(top - 1, top)]);
        assert_eq!(s.add(top, top), vec![]);
        assert_eq!(s.remove(top - 1, top), Ok(vec![(top - 1, top - 1)]));
        assert_eq!(s.remove(top, top), Ok(vec![(top, top)]));
        assert_eq!(s.pages(), 0);
    }

    #[test]
    fn many_buffers_in_any_order_leave_nothing_behind() {
        let mut s = Space::new();
        let bufs: Vec<(u64, u64)> = (0..50u64)
            .map(|i| (i * 7 % 61, i * 7 % 61 + i % 5))
            .collect();
        let mut mapped = vec![0u32; 80];
        for &(f, l) in &bufs {
            let fresh = s.add(f, l);
            for p in f..=l {
                let was = mapped[p as usize];
                mapped[p as usize] += 1;
                assert_eq!(fresh.iter().any(|&(a, b)| a <= p && p <= b), was == 0);
            }
        }
        for &(f, l) in bufs.iter().rev() {
            let gone = s.remove(f, l).unwrap();
            for p in f..=l {
                mapped[p as usize] -= 1;
                assert_eq!(
                    gone.iter().any(|&(a, b)| a <= p && p <= b),
                    mapped[p as usize] == 0
                );
            }
        }
        assert_eq!(s.pages(), 0);
    }

    #[test]
    fn runs_of_merges_pages_that_follow_each_other() {
        assert!(runs_of(&[]).is_empty());
        assert_eq!(runs_of(&[0x5000]), vec![(5, 5)]);
        assert_eq!(runs_of(&[0x5000, 0x6000, 0x7000]), vec![(5, 7)]);
        // a gap, a page twice, and a step back: separate runs in list order
        assert_eq!(
            runs_of(&[0x5000, 0x7000, 0x7000, 0x3000]),
            vec![(5, 5), (7, 7), (7, 7), (3, 3)]
        );
        // the offset inside a page does not count
        assert_eq!(runs_of(&[0x5123, 0x6fff]), vec![(5, 6)]);
        // the last page of the address space does not overflow
        assert_eq!(
            runs_of(&[u64::MAX, 0]),
            vec![(u64::MAX >> 12, u64::MAX >> 12), (0, 0)]
        );
    }

    #[test]
    fn segments_name_every_page_with_its_users() {
        let mut s = Space::new();
        s.add(10, 19);
        s.add(15, 24);
        assert_eq!(s.segments(), vec![(10, 14, 1), (15, 19, 2), (20, 24, 1)]);
        // taking every segment out as often as it has users empties the space
        for (f, l, refs) in s.segments() {
            for _ in 0..refs {
                s.remove(f, l).unwrap();
            }
        }
        assert_eq!(s.pages(), 0);
        assert!(s.segments().is_empty());
    }
}
