//! Entering and removing identity pages in a second-level page table, and walking it like the
//! unit does – over any memory that implements [`Memory`] (the kernel: physical pages; the tests:
//! a map). Entry format (VT-d specification 9.8): bit 0 read, bit 1 write, bit 7 PS (a 2 MiB leaf
//! on level 2), bits 51:12 the address.

use crate::{Page, PageSize, ADDR_MASK, PAGE_4K};

/// The memory the tables live in.
pub trait Memory {
    /// The 64-bit table entry at `addr`.
    fn read(&mut self, addr: u64) -> u64;
    /// Writes the 64-bit table entry at `addr` (the kernel also writes it back to memory where a
    /// unit does not snoop the caches).
    fn write(&mut self, addr: u64, v: u64);
    /// A fresh table page, all entries zero; `None` without memory.
    fn zeroed_page(&mut self) -> Option<u64>;
}

const RW: u64 = 0b11;
const PS: u64 = 1 << 7;

/// Index of `gpa` in a table of level `lvl` (1 = the 4 KiB level).
fn index(gpa: u64, lvl: u32) -> u64 {
    (gpa >> (12 + 9 * (lvl - 1))) & 0x1ff
}

/// Enters one identity page (4 KiB on level 1 or 2 MiB on level 2), read and write, into the
/// table at `root` of depth `levels`; intermediate tables are made as needed. A 4 KiB page inside
/// a 2 MiB page that is already there is covered and left alone. `None`: no memory for a table
/// (what was entered so far stays).
pub fn map<M: Memory>(m: &mut M, root: u64, levels: u32, page: Page) -> Option<()> {
    let leaf = match page.size {
        PageSize::Large => 2,
        PageSize::Small => 1,
    };
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > leaf {
        let e = tbl + index(page.addr, lvl) * 8;
        let mut ent = m.read(e);
        if ent & 1 != 0 && ent & PS != 0 {
            return Some(());
        }
        if ent & 1 == 0 {
            let next = m.zeroed_page()?;
            ent = next | RW;
            m.write(e, ent);
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
    let ps = if leaf == 2 { PS } else { 0 };
    m.write(tbl + index(page.addr, leaf) * 8, page.addr | ps | RW);
    Some(())
}

/// What [`unmap`] found at a 4 KiB page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unmapped {
    /// The 4 KiB entry was there and is cleared now.
    Cleared,
    /// Nothing was mapped there.
    Absent,
    /// A 2 MiB page covers it; left alone (only reserved regions use large pages in a device's
    /// own domain, and they are never removed).
    InLarge,
}

/// Removes the 4 KiB identity page at `addr` from the table at `root`. The intermediate tables
/// stay (they are few and get reused by the next buffer nearby).
pub fn unmap<M: Memory>(m: &mut M, root: u64, levels: u32, addr: u64) -> Unmapped {
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let e = tbl + index(addr, lvl) * 8;
        let ent = m.read(e);
        if ent & RW == 0 {
            return Unmapped::Absent;
        }
        if lvl == 1 {
            m.write(e, 0);
            return Unmapped::Cleared;
        }
        if lvl == 2 && ent & PS != 0 {
            return Unmapped::InLarge;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
}

/// Whether the table at `root` translates the device address `gpa` (walks it like the unit).
pub fn translates<M: Memory>(m: &mut M, root: u64, levels: u32, gpa: u64) -> bool {
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let ent = m.read(tbl + index(gpa, lvl) * 8);
        if ent & RW == 0 {
            return false;
        }
        if lvl == 1 || (lvl == 2 && ent & PS != 0) {
            return true;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
}

/// Enters the 4 KiB pages `first..=last` (page numbers). On a missing table page the pages entered
/// by this call are removed again and the call fails – the caller then gives the buffer back.
pub fn map_run<M: Memory>(m: &mut M, root: u64, levels: u32, first: u64, last: u64) -> Option<()> {
    for p in first..=last {
        let page = Page {
            addr: p * PAGE_4K,
            size: PageSize::Small,
        };
        if map(m, root, levels, page).is_none() {
            for q in first..p {
                unmap(m, root, levels, q * PAGE_4K);
            }
            return None;
        }
    }
    Some(())
}

/// Removes the 4 KiB pages `first..=last` (page numbers); how many entries were cleared.
pub fn unmap_run<M: Memory>(m: &mut M, root: u64, levels: u32, first: u64, last: u64) -> u64 {
    (first..=last)
        .filter(|&p| unmap(m, root, levels, p * PAGE_4K) == Unmapped::Cleared)
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pages;
    use std::collections::HashMap;

    /// Table pages in a map, numbered from 1 GiB up; `budget` limits how many may be made.
    struct Mem {
        words: HashMap<u64, u64>,
        next: u64,
        budget: usize,
        writes: usize,
    }

    impl Mem {
        fn new(budget: usize) -> Self {
            Mem {
                words: HashMap::new(),
                next: 1 << 30,
                budget,
                writes: 0,
            }
        }
    }

    impl Memory for Mem {
        fn read(&mut self, addr: u64) -> u64 {
            assert_eq!(addr % 8, 0);
            *self.words.get(&addr).unwrap_or(&0)
        }
        fn write(&mut self, addr: u64, v: u64) {
            self.writes += 1;
            self.words.insert(addr, v);
        }
        fn zeroed_page(&mut self) -> Option<u64> {
            if self.budget == 0 {
                return None;
            }
            self.budget -= 1;
            let p = self.next;
            self.next += PAGE_4K;
            Some(p)
        }
    }

    fn root(m: &mut Mem) -> u64 {
        m.zeroed_page().unwrap()
    }

    #[test]
    fn mapped_buffer_translates_its_neighbours_do_not() {
        for levels in [3, 4] {
            let mut m = Mem::new(100);
            let r = root(&mut m);
            map_run(&mut m, r, levels, 0x1234, 0x1236).unwrap();
            assert!(translates(&mut m, r, levels, 0x1234 * PAGE_4K));
            assert!(translates(&mut m, r, levels, 0x1237 * PAGE_4K - 1));
            assert!(!translates(&mut m, r, levels, 0x1234 * PAGE_4K - 1));
            assert!(!translates(&mut m, r, levels, 0x1237 * PAGE_4K));
            assert!(!translates(&mut m, r, levels, 0));
        }
    }

    #[test]
    fn unmap_takes_exactly_the_buffer_away() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        map_run(&mut m, r, 4, 10, 20).unwrap();
        assert_eq!(unmap_run(&mut m, r, 4, 12, 13), 2);
        for p in 10..=20 {
            assert_eq!(
                translates(&mut m, r, 4, p * PAGE_4K),
                !(12..=13).contains(&p),
                "page {p}"
            );
        }
        assert_eq!(unmap(&mut m, r, 4, 12 * PAGE_4K), Unmapped::Absent);
        assert_eq!(unmap(&mut m, r, 4, 1 << 40), Unmapped::Absent);
    }

    #[test]
    fn large_page_of_a_reserved_region_is_left_alone() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        for page in Pages::new(0x40_0000, 0x7f_ffff) {
            map(&mut m, r, 4, page).unwrap();
        }
        // a buffer in it: covered, nothing new
        let before = m.writes;
        map_run(&mut m, r, 4, 0x400, 0x401).unwrap();
        assert_eq!(m.writes, before);
        assert_eq!(unmap(&mut m, r, 4, 0x40_0000), Unmapped::InLarge);
        assert!(translates(&mut m, r, 4, 0x40_0000));
    }

    #[test]
    fn missing_table_memory_rolls_the_run_back() {
        // root + 2 intermediate tables + 1 level-1 table: the first 2 MiB block fits, the next not
        let mut m = Mem::new(4);
        let r = root(&mut m);
        assert!(map_run(&mut m, r, 4, 0x1fe, 0x201).is_none());
        for p in 0x1fe..=0x201 {
            assert!(!translates(&mut m, r, 4, p * PAGE_4K), "page {p:#x}");
        }
    }

    #[test]
    fn tables_are_reused_by_the_next_buffer() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        map_run(&mut m, r, 4, 0x100, 0x100).unwrap();
        let used = 100 - m.budget;
        unmap_run(&mut m, r, 4, 0x100, 0x100);
        map_run(&mut m, r, 4, 0x101, 0x101).unwrap();
        assert_eq!(100 - m.budget, used);
    }
}
