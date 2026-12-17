//! Entering and removing identity pages in a DMA page table, and walking it like the unit does –
//! over any memory that implements [`Memory`] (the kernel: physical pages; the tests: a map). Two
//! entry formats ([`Format`]):
//!
//! * Intel VT-d second-level entries (VT-d specification 9.8): bit 0 read, bit 1 write, bit 7 PS
//!   (a 2 MiB leaf on level 2), bits 51:12 the address; an empty entry is 0.
//! * AMD-Vi I/O page table entries (AMD I/O Virtualization Technology specification 48882, "I/O
//!   page tables"): bit 0 PR, bits 11:9 the level of the table the entry points to (0 = a leaf,
//!   on level 2 a 2 MiB page), bits 51:12 the address, bit 61 IR, bit 62 IW. An empty entry has
//!   PR = 0 and level field 1 ([`Format::empty`]): the unit ignores every bit of a not-present
//!   entry, and an emulator that only checks PR on entries with a level field reports the fault
//!   all the same.

use crate::{Page, PageSize, ADDR_MASK, PAGE_2M, PAGE_4K};

/// The memory the tables live in.
pub trait Memory {
    /// The 64-bit table entry at `addr`.
    fn read(&mut self, addr: u64) -> u64;
    /// Writes the 64-bit table entry at `addr` (the kernel also writes it back to memory where a
    /// unit does not snoop the caches).
    fn write(&mut self, addr: u64, v: u64);
    /// A fresh table page, every entry [`Format::empty`] of [`Memory::format`]; `None` without
    /// memory.
    fn zeroed_page(&mut self) -> Option<u64>;
    /// The entry format of the tables (VT-d unless said otherwise).
    fn format(&self) -> Format {
        Format::VtD
    }
}

const RW: u64 = 0b11;
const PS: u64 = 1 << 7;
/// AMD-Vi: IR (bit 61) and IW (bit 62).
const AMD_RW: u64 = (1 << 61) | (1 << 62);

/// The entry format of a DMA page table.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Format {
    /// Intel VT-d second-level tables.
    #[default]
    VtD,
    /// AMD-Vi I/O page tables (host page tables, version 1 format).
    AmdVi,
}

impl Format {
    /// The value of an entry that maps nothing. VT-d: 0. AMD-Vi: PR = 0 with level field 1 – the
    /// unit treats it as not present like 0 (all other bits of a not-present entry are ignored).
    pub const fn empty(self) -> u64 {
        match self {
            Format::VtD => 0,
            Format::AmdVi => 1 << 9,
        }
    }

    /// The access bits of an entry (read and write).
    const fn rw(self) -> u64 {
        match self {
            Format::VtD => RW,
            Format::AmdVi => AMD_RW,
        }
    }

    /// Whether `e` is present.
    const fn present(self, e: u64) -> bool {
        e & 1 != 0 && e & self.rw() != 0
    }

    /// Whether the present entry `e` on level `lvl` (above 1) is a leaf (a 2 MiB page on level 2).
    const fn large(self, e: u64, lvl: u32) -> bool {
        match self {
            Format::VtD => e & PS != 0,
            Format::AmdVi => lvl >= 2 && (e >> 9) & 7 == 0,
        }
    }

    /// An entry on level `lvl` that points to the table `next` of level `lvl - 1`.
    const fn table(self, next: u64, lvl: u32) -> u64 {
        match self {
            Format::VtD => next | RW,
            Format::AmdVi => next | ((lvl as u64 - 1) << 9) | AMD_RW | 1,
        }
    }

    /// A leaf on level `lvl` (1: 4 KiB, 2: 2 MiB) that maps `addr` for reading and writing.
    const fn leaf(self, addr: u64, lvl: u32) -> u64 {
        match self {
            Format::VtD if lvl == 2 => addr | PS | RW,
            Format::VtD => addr | RW,
            Format::AmdVi => addr | AMD_RW | 1,
        }
    }

    /// A bit the unit ignores in a present leaf: marks the 2 MiB entries of buffers
    /// (VT-d bit 10, AMD-Vi bit 2).
    const fn buffer(self) -> u64 {
        match self {
            Format::VtD => 1 << 10,
            Format::AmdVi => 1 << 2,
        }
    }
}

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
    let f = m.format();
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > leaf {
        let e = tbl + index(page.addr, lvl) * 8;
        let mut ent = m.read(e);
        if f.present(ent) && f.large(ent, lvl) {
            return Some(());
        }
        if !f.present(ent) {
            let next = m.zeroed_page()?;
            ent = f.table(next, lvl);
            m.write(e, ent);
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
    m.write(tbl + index(page.addr, leaf) * 8, f.leaf(page.addr, leaf));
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
    let f = m.format();
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let e = tbl + index(addr, lvl) * 8;
        let ent = m.read(e);
        if !f.present(ent) {
            return Unmapped::Absent;
        }
        if lvl == 1 {
            m.write(e, f.empty());
            return Unmapped::Cleared;
        }
        if lvl == 2 && f.large(ent, lvl) {
            return Unmapped::InLarge;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
}

/// Whether the table at `root` translates the device address `gpa` (walks it like the unit).
pub fn translates<M: Memory>(m: &mut M, root: u64, levels: u32, gpa: u64) -> bool {
    let f = m.format();
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let ent = m.read(tbl + index(gpa, lvl) * 8);
        if !f.present(ent) {
            return false;
        }
        if lvl == 1 || (lvl == 2 && f.large(ent, lvl)) {
            return true;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
}

// A 2 MiB entry that [`map_run`] made for a buffer carries [`Format::buffer`] (a bit the unit
// ignores): only such entries are split or cleared again by [`unmap_run`]; the large pages of
// reserved regions and of the shared domain stay as they are.

/// Pages per 2 MiB entry.
const SPAN: u64 = PAGE_2M / PAGE_4K;

/// Whether the level-2 slot of `addr` is still empty (no 2 MiB page, no level-1 table): only then
/// may a whole 2 MiB block of a buffer go in as one entry.
fn large_slot_free<M: Memory>(m: &mut M, root: u64, levels: u32, addr: u64) -> bool {
    let f = m.format();
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let ent = m.read(tbl + index(addr, lvl) * 8);
        if !f.present(ent) {
            return true;
        }
        if lvl == 2 || f.large(ent, lvl) {
            return false;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
}

/// Enters the pages `first..=last` (page numbers): every aligned 2 MiB block wholly inside the run
/// whose slot is still empty as one 2 MiB entry (one IOTLB entry of the unit instead of 512 â€“ a
/// device streaming large buffers, such as the GPU reading the weights of a model, would otherwise
/// miss the IOTLB every 4 KiB), the rest as 4 KiB pages. On a missing table page the pages entered
/// by this call are removed again and the call fails â€“ the caller then gives the buffer back.
pub fn map_run<M: Memory>(m: &mut M, root: u64, levels: u32, first: u64, last: u64) -> Option<()> {
    let mut p = first;
    while p <= last {
        let addr = p * PAGE_4K;
        let large = p.is_multiple_of(SPAN) && last - p >= SPAN - 1 && large_slot_free(m, root, levels, addr);
        let size = if large { PageSize::Large } else { PageSize::Small };
        let done = map(m, root, levels, Page { addr, size });
        if done.is_none() {
            if p > first {
                unmap_run(m, root, levels, first, p - 1);
            }
            return None;
        }
        if large {
            let e = level2_entry(m, root, levels, addr)?;
            let v = m.read(e);
            let mark = m.format().buffer();
            m.write(e, v | mark);
            p += SPAN;
        } else {
            p += 1;
        }
    }
    Some(())
}

/// Address of the level-2 entry that covers `addr`, if the tables above it exist.
fn level2_entry<M: Memory>(m: &mut M, root: u64, levels: u32, addr: u64) -> Option<u64> {
    let f = m.format();
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > 2 {
        let ent = m.read(tbl + index(addr, lvl) * 8);
        if !f.present(ent) || f.large(ent, lvl) {
            return None;
        }
        tbl = ent & ADDR_MASK;
        lvl -= 1;
    }
    Some(tbl + index(addr, 2) * 8)
}

/// Replaces the buffer's 2 MiB entry at `e` (block from `base`) by a level-1 table with the same
/// 512 pages, so single pages can leave. `false` without memory for the table.
fn split<M: Memory>(m: &mut M, e: u64, base: u64) -> bool {
    let f = m.format();
    let Some(t) = m.zeroed_page() else { return false };
    for i in 0..SPAN {
        let a = base + i * PAGE_4K;
        m.write(t + i * 8, f.leaf(a, 1));
    }
    m.write(e, f.table(t, 2));
    true
}

/// Removes the pages `first..=last` (page numbers); how many 4 KiB pages left the table. A 2 MiB
/// entry of a buffer goes as a whole where the run covers its block, otherwise it is split first.
/// Without memory for that split the whole block goes: the device then faults on pages it may
/// still use, but never reaches one that was given back.
pub fn unmap_run<M: Memory>(m: &mut M, root: u64, levels: u32, first: u64, last: u64) -> u64 {
    let (mut p, mut cleared) = (first, 0);
    while p <= last {
        let addr = p * PAGE_4K;
        match unmap(m, root, levels, addr) {
            Unmapped::Cleared => cleared += 1,
            Unmapped::Absent => {}
            Unmapped::InLarge => {
                let base = p - p % SPAN;
                let Some(e) = level2_entry(m, root, levels, addr) else { break };
                let f = m.format();
                if m.read(e) & f.buffer() == 0 {
                    // a reserved region's or the shared domain's large page: left alone
                } else if (base >= first && base + SPAN - 1 <= last) || !split(m, e, base * PAGE_4K) {
                    m.write(e, f.empty());
                    cleared += SPAN;
                    p = base + SPAN;
                    continue;
                } else {
                    continue;
                }
            }
        }
        p += 1;
    }
    cleared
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
        format: Format,
    }

    impl Mem {
        fn new(budget: usize) -> Self {
            Mem {
                words: HashMap::new(),
                next: 1 << 30,
                budget,
                writes: 0,
                format: Format::VtD,
            }
        }

        fn amd(budget: usize) -> Self {
            Mem { format: Format::AmdVi, ..Mem::new(budget) }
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
            for i in 0..512 {
                self.words.insert(p + i * 8, self.format.empty());
            }
            Some(p)
        }
        fn format(&self) -> Format {
            self.format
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
    fn whole_blocks_of_a_buffer_go_in_as_2_mib_entries() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        // 0x3ff..=0xa00: one 4 KiB page, 3 whole 2 MiB blocks (0x400..0x9ff), one 4 KiB page
        map_run(&mut m, r, 4, 0x3ff, 0xa00).unwrap();
        for p in [0x3ffu64, 0x400, 0x5ff, 0x9ff, 0xa00] {
            assert!(translates(&mut m, r, 4, p * PAGE_4K), "page {p:#x}");
        }
        assert!(!translates(&mut m, r, 4, 0xa01 * PAGE_4K));
        assert_eq!(unmap(&mut m, r, 4, 0x400 * PAGE_4K), Unmapped::InLarge);
        assert_eq!(unmap_run(&mut m, r, 4, 0x3ff, 0xa00), 0xa00 - 0x3ff + 1);
        for p in 0x3ff..=0xa00 {
            assert!(!translates(&mut m, r, 4, p * PAGE_4K), "page {p:#x}");
        }
    }

    #[test]
    fn part_of_a_2_mib_entry_leaves_by_a_split() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        map_run(&mut m, r, 4, 0x400, 0x5ff).unwrap();
        assert_eq!(unmap_run(&mut m, r, 4, 0x410, 0x41f), 16);
        for p in 0x400..=0x5ff {
            assert_eq!(translates(&mut m, r, 4, p * PAGE_4K), !(0x410..=0x41f).contains(&p), "page {p:#x}");
        }
    }

    #[test]
    fn without_memory_for_a_split_the_whole_block_goes() {
        // root + 2 intermediate tables + level-2 table, nothing left for a split
        let mut m = Mem::new(3);
        let r = root(&mut m);
        map_run(&mut m, r, 4, 0x400, 0x5ff).unwrap();
        assert_eq!(unmap_run(&mut m, r, 4, 0x410, 0x410), SPAN);
        assert!(!translates(&mut m, r, 4, 0x400 * PAGE_4K));
    }

    #[test]
    fn a_block_with_4_kib_pages_already_in_stays_4_kib() {
        let mut m = Mem::new(100);
        let r = root(&mut m);
        map_run(&mut m, r, 4, 0x405, 0x405).unwrap();
        map_run(&mut m, r, 4, 0x400, 0x5ff).unwrap();
        assert_eq!(unmap(&mut m, r, 4, 0x400 * PAGE_4K), Unmapped::Cleared);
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

    /// Walks an AMD-Vi table the way the unit (and QEMU's model of it) does: every entry with a
    /// level field 1..=6 must be present with IR and IW, a level field 0 ends the walk.
    fn amd_walk(m: &mut Mem, root: u64, levels: u32, addr: u64) -> Option<u64> {
        let mut tbl = root;
        let mut lvl = levels as u64;
        loop {
            let e = m.read(tbl + ((addr >> (12 + 9 * (lvl - 1))) & 0x1ff) * 8);
            if e & 1 == 0 || e & AMD_RW != AMD_RW {
                return None;
            }
            let next = (e >> 9) & 7;
            if next == 0 {
                let size = 1u64 << (12 + 9 * (lvl - 1));
                return Some((e & ADDR_MASK) | (addr & (size - 1)));
            }
            assert_eq!(next, lvl - 1, "level field names the next table");
            tbl = e & ADDR_MASK;
            lvl = next;
        }
    }

    #[test]
    fn amd_entries_are_walked_like_the_unit_does() {
        let mut m = Mem::amd(100);
        let r = root(&mut m);
        // one 4 KiB page, one whole 2 MiB block, one 4 KiB page
        map_run(&mut m, r, 4, 0x3ff, 0x600).unwrap();
        for p in [0x3ffu64, 0x400, 0x5ff, 0x600] {
            assert_eq!(amd_walk(&mut m, r, 4, p * PAGE_4K + 8), Some(p * PAGE_4K + 8), "page {p:#x}");
            assert!(translates(&mut m, r, 4, p * PAGE_4K));
        }
        assert_eq!(amd_walk(&mut m, r, 4, 0x601 * PAGE_4K), None);
        assert_eq!(amd_walk(&mut m, r, 4, 0x3fe * PAGE_4K), None);
        // the 2 MiB block is one leaf on level 2 with the buffer mark
        let e = level2_entry(&mut m, r, 4, 0x400 * PAGE_4K).unwrap();
        let v = m.read(e);
        assert_eq!(v, 0x40_0000 | AMD_RW | 1 | Format::AmdVi.buffer());
    }

    #[test]
    fn amd_removed_pages_are_empty_not_zero() {
        let mut m = Mem::amd(100);
        let r = root(&mut m);
        map_run(&mut m, r, 3, 0x400, 0x5ff).unwrap();
        assert_eq!(unmap_run(&mut m, r, 3, 0x410, 0x410), 1);
        assert_eq!(amd_walk(&mut m, r, 3, 0x410 * PAGE_4K), None);
        assert_eq!(amd_walk(&mut m, r, 3, 0x411 * PAGE_4K), Some(0x411 * PAGE_4K));
        // the split table: the removed page is the empty entry (PR = 0, level field 1)
        let e = level2_entry(&mut m, r, 3, 0x400 * PAGE_4K).unwrap();
        let t = m.read(e) & ADDR_MASK;
        assert_eq!(m.read(t + 0x10 * 8), Format::AmdVi.empty());
        assert_eq!(Format::AmdVi.empty() & 1, 0);
        assert_eq!(unmap_run(&mut m, r, 3, 0x400, 0x5ff), SPAN - 1);
        for p in 0x400..=0x5ff {
            assert_eq!(amd_walk(&mut m, r, 3, p * PAGE_4K), None, "page {p:#x}");
        }
    }

    #[test]
    fn amd_large_page_of_a_reserved_region_is_left_alone() {
        let mut m = Mem::amd(100);
        let r = root(&mut m);
        for page in Pages::new(0x40_0000, 0x7f_ffff) {
            map(&mut m, r, 4, page).unwrap();
        }
        assert_eq!(unmap_run(&mut m, r, 4, 0x400, 0x401), 0);
        assert_eq!(amd_walk(&mut m, r, 4, 0x40_1000), Some(0x40_1000));
    }
}
