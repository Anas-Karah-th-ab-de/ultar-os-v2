//! Per-process page tables of the GT (PPGTT): the address space a context's batches and buffers
//! live in. Four levels of 512 entries map 48-bit addresses to 4 KiB pages, like the CPU's.
//! Memory that is contiguous over an aligned 2 MiB gets one entry of the third level instead of
//! 512 page entries: the GT needs far fewer translations for large buffers.
//! A range can also be mapped to *nothing* ("null": writes vanish, reads give zero); such a range
//! uses one entry per 1 GiB or 2 MiB where it is aligned, so gigabytes cost a handful of entries.
//! Entry encoding follows `xe_vm.c` (`xelp_pte_encode_*`) and `regs/xe_gtt_defs.h` of the Linux
//! `xe` driver (MIT).
//!
//! The tables are ordinary memory pages; [`Tables`] is how this module reaches them (the kernel
//! hands out zeroed pages and writes through to memory, the tests use a map).

use crate::{Error, Result};
use alloc::vec::Vec;

/// Size of a page and of a page table.
pub const PAGE: u64 = 4096;
/// Addresses the tables can map (48 bits).
pub const ADDRESS_SPACE: u64 = 1 << 48;

const PRESENT: u64 = 1 << 0;
const RW: u64 = 1 << 1;
const PAT0: u64 = 1 << 3;
const PAT1: u64 = 1 << 4;
/// An entry of a middle level that maps its whole span itself (2 MiB or 1 GiB) – no table below.
const HUGE: u64 = 1 << 7;
/// The entry maps to nothing: writes are dropped, reads return zero (`XE_PTE_NULL`).
const NULL: u64 = 1 << 9;
const ADDR: u64 = 0x000f_ffff_ffff_f000;
/// Marks an address given to [`Ppgtt::map_cached`] as an offset into the chip's own memory (the stolen memory
/// that holds the firmware's picture on bare metal) instead of a page of RAM: `XE_PPGTT_PTE_DM`, graphics
/// 12.70 and later. Such a page is not reported as memory ([`Ppgtt::lookup`], [`Ppgtt::mapped`]): it does
/// not belong to the device's IOMMU domain, and whatever RAM has that number is not meant.
pub const DEVICE_MEMORY: u64 = 1 << 11;
/// The highest level whose entries may map their span themselves (1 GiB).
const MAX_HUGE_LEVEL: u32 = 2;
/// Cache attribute index 3 of Xe_LPG: write-back, and the GT keeps the CPU's caches coherent.
const CACHE_WB_COHERENT: u64 = PAT0 | PAT1;
const ENTRY_FLAGS: u64 = PRESENT | RW | CACHE_WB_COHERENT;
/// Bit 2 of a page's cache attribute index (bits 0 and 1 are PAT0, PAT1).
const PAT2: u64 = 1 << 7;
/// Index of write-back with the GT coherent to the CPU's caches.
pub const PAT_WB_COHERENT: u8 = 3;

/// Bit 2 of the cache attribute index in an entry that maps 2 MiB itself.
const PAT2_HUGE: u64 = 1 << 12;
/// Pages one 2 MiB entry maps.
const HUGE_PAGES: usize = 512;

/// The bits of a page entry (4 KiB) for cache attribute index `pat` (`xelp_pte_encode_pat`).
fn pat_bits(pat: u8) -> u64 {
    let bit = |n: u8, b: u64| if pat & (1 << n) != 0 { b } else { 0 };
    bit(0, PAT0) | bit(1, PAT1) | bit(2, PAT2)
}

/// The same for an entry that maps 2 MiB (bit 2 of the index sits elsewhere there).
fn pat_bits_huge(pat: u8) -> u64 {
    let low = pat_bits(pat) & (PAT0 | PAT1);
    low | if pat & 4 != 0 { PAT2_HUGE } else { 0 }
}

/// The 4 KiB entries that together map what the 2 MiB entry `entry` maps.
fn split_huge(entry: u64, k: u64) -> u64 {
    let base = entry & ADDR & !(span(1) - 1);
    let pat = (entry & (PAT0 | PAT1)) | if entry & PAT2_HUGE != 0 { PAT2 } else { 0 };
    (base + k * PAGE) | PRESENT | RW | pat
}

/// Whether `phys[i..]` starts 512 pages that are contiguous and aligned to 2 MiB, at an address
/// `at` that is aligned as well.
fn huge_run(phys: &[u64], i: usize, at: u64) -> bool {
    let big = span(1);
    let Some(run) = phys.get(i..i + HUGE_PAGES) else {
        return false;
    };
    at.is_multiple_of(big)
        && run[0].is_multiple_of(big)
        && run
            .iter()
            .enumerate()
            .all(|(k, p)| *p == run[0] + k as u64 * PAGE)
}

/// Access to the pages that hold the tables.
pub trait Tables {
    /// A new zeroed page; `None` when memory is out.
    fn alloc(&mut self) -> Option<u64>;
    /// Reads entry `index` (0..512) of the table at `table`.
    fn read(&mut self, table: u64, index: usize) -> u64;
    /// Writes entry `index` of the table at `table`.
    fn write(&mut self, table: u64, index: usize, entry: u64);
}

/// One address space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ppgtt {
    root: u64,
    pages: Vec<u64>,
    /// Every address without a mapping is mapped to nothing (reads zero, writes dropped) instead
    /// of faulting: Linux' scratch page, which Mesa asks for.
    scratch: bool,
}

fn index(va: u64, level: u32) -> usize {
    ((va >> (12 + 9 * level)) & 0x1ff) as usize
}

/// Bytes one entry of a table at `level` covers (level 0: a page).
fn span(level: u32) -> u64 {
    PAGE << (9 * level)
}

/// A null entry for `level`.
/// Appends the memory below `table` (a table of `level`) to `out` as runs of page numbers.
fn collect(mem: &mut impl Tables, table: u64, level: u32, out: &mut Vec<(u64, u64)>) {
    for i in 0..512 {
        let entry = mem.read(table, i);
        if entry & PRESENT == 0 || entry & NULL != 0 {
            continue;
        }
        if level == 0 && entry & DEVICE_MEMORY != 0 {
            continue;
        }
        if level > 0 && entry & HUGE == 0 {
            collect(mem, entry & ADDR, level - 1, out);
            continue;
        }
        // a page, or a 2 MiB / 1 GiB entry (its low address bits carry the third cache bit)
        let first = (entry & ADDR & !(span(level) - 1)) / PAGE;
        let last = first + span(level) / PAGE - 1;
        match out.last_mut() {
            Some(run) if run.1 + 1 == first => run.1 = last,
            _ => out.push((first, last)),
        }
    }
}

fn null_entry(level: u32) -> u64 {
    PRESENT | RW | NULL | if level > 0 { HUGE } else { 0 }
}

/// The entries of a table at `level` that `[start, end)` touches: index, and the part of the
/// range inside that entry.
fn entries(level: u32, start: u64, end: u64) -> impl Iterator<Item = (usize, u64, u64)> {
    let s = span(level);
    let mut at = start;
    core::iter::from_fn(move || {
        if at >= end {
            return None;
        }
        let stop = ((at / s + 1) * s).min(end);
        let item = (index(at, level), at, stop);
        at = stop;
        Some(item)
    })
}

fn check(va: u64, pages: u64) -> Result<()> {
    let end = pages.checked_mul(PAGE).and_then(|len| va.checked_add(len));
    if !va.is_multiple_of(PAGE) || !end.is_some_and(|e| e <= ADDRESS_SPACE) {
        return Err(Error::Invalid("PPGTT address range"));
    }
    Ok(())
}

impl Ppgtt {
    /// An empty address space (one page for the top-level table).
    pub fn new(mem: &mut impl Tables) -> Result<Ppgtt> {
        let root = mem
            .alloc()
            .ok_or(Error::Invalid("no memory for a page table"))?;
        Ok(Ppgtt {
            root,
            pages: alloc::vec![root],
            scratch: false,
        })
    }

    /// An address space in which every address without a mapping reads zero and drops writes
    /// (`DRM_XE_VM_CREATE_FLAG_SCRATCH_PAGE`): 1 GiB null entries everywhere, 512 table pages.
    /// A job that touches memory outside its buffers then does not fault (and hang its engine).
    pub fn new_scratch(mem: &mut impl Tables) -> Result<Ppgtt> {
        let mut p = Ppgtt::new(mem)?;
        p.scratch = true;
        let root = p.root;
        p.fill_null(mem, root, 3, 0, ADDRESS_SPACE)?;
        Ok(p)
    }

    /// Whether this is a scratch address space ([`Ppgtt::new_scratch`]).
    pub fn is_scratch(&self) -> bool {
        self.scratch
    }

    /// Checks that `[va, end)` holds no mapping and, in a scratch space, removes the null
    /// entries there so the range can be mapped.
    fn make_room(&mut self, mem: &mut impl Tables, va: u64, end: u64) -> Result<()> {
        let root = self.root;
        let taken = if self.scratch {
            self.real_in(mem, root, 3, va, end)
        } else {
            self.mapped_in(mem, root, 3, va, end)
        };
        if taken {
            return Err(Error::Invalid("PPGTT range already mapped"));
        }
        if self.scratch {
            self.clear_in(mem, root, 3, va, end)?;
        }
        Ok(())
    }

    /// Whether memory (not nothing) is mapped in `[start, end)` below `table`.
    fn real_in(
        &mut self,
        mem: &mut impl Tables,
        table: u64,
        level: u32,
        start: u64,
        end: u64,
    ) -> bool {
        entries(level, start, end).any(|(i, from, to)| {
            let entry = mem.read(table, i);
            if entry & PRESENT == 0 || entry & NULL != 0 {
                return false;
            }
            level == 0 || entry & HUGE != 0 || self.real_in(mem, entry & ADDR, level - 1, from, to)
        })
    }

    /// Address of the top-level table (goes into the context image).
    pub fn root(&self) -> u64 {
        self.root
    }

    /// Every page the tables occupy (to give back when the address space ends).
    pub fn table_pages(&self) -> &[u64] {
        &self.pages
    }

    /// The last-level table for `va`; with `create` missing levels are added.
    fn leaf(&mut self, mem: &mut impl Tables, va: u64, create: bool) -> Result<Option<u64>> {
        let mut table = self.root;
        for level in (1..=3).rev() {
            let i = index(va, level);
            let entry = mem.read(table, i);
            table = if entry & PRESENT != 0 && entry & HUGE != 0 {
                // a null range sits here: no table below
                return if create {
                    Err(Error::Invalid("PPGTT range already mapped"))
                } else {
                    Ok(None)
                };
            } else if entry & PRESENT != 0 {
                entry & ADDR
            } else if create {
                let next = mem
                    .alloc()
                    .ok_or(Error::Invalid("no memory for a page table"))?;
                self.pages.push(next);
                mem.write(table, i, next | ENTRY_FLAGS);
                next
            } else {
                return Ok(None);
            };
        }
        Ok(Some(table))
    }

    /// Maps the memory pages `phys` (page-aligned addresses, those of the chip's own memory with
    /// [`DEVICE_MEMORY`]) at `va` and following. Refuses a range that is mapped already.
    pub fn map(&mut self, mem: &mut impl Tables, va: u64, phys: &[u64]) -> Result<()> {
        self.map_cached(mem, va, phys, PAT_WB_COHERENT).map(|_| ())
    }

    /// [`Ppgtt::map`] with cache attribute `pat` (index 0–4 of the GT's PAT table; programs name
    /// it in their bind requests). Returns how many 2 MiB entries it used.
    pub fn map_cached(
        &mut self,
        mem: &mut impl Tables,
        va: u64,
        phys: &[u64],
        pat: u8,
    ) -> Result<usize> {
        if pat > 4 {
            return Err(Error::Invalid("PPGTT cache attribute"));
        }
        check(va, phys.len() as u64)?;
        if phys.iter().any(|p| p & !(ADDR | DEVICE_MEMORY) != 0) {
            return Err(Error::Invalid("PPGTT page address"));
        }
        self.make_room(mem, va, va + phys.len() as u64 * PAGE)?;
        let (mut i, mut huge) = (0, 0);
        while i < phys.len() {
            let at = va + i as u64 * PAGE;
            if huge_run(phys, i, at) {
                let mut table = self.root;
                for level in [3, 2] {
                    table = self.child(mem, table, index(at, level))?;
                }
                mem.write(
                    table,
                    index(at, 1),
                    phys[i] | PRESENT | RW | HUGE | pat_bits_huge(pat),
                );
                i += HUGE_PAGES;
                huge += 1;
                continue;
            }
            if let Some(leaf) = self.leaf(mem, at, true)? {
                mem.write(leaf, index(at, 0), phys[i] | PRESENT | RW | pat_bits(pat));
            }
            i += 1;
        }
        Ok(huge)
    }

    /// Removes the mapping of `pages` pages at `va` (the tables themselves stay). The caller
    /// invalidates the GT's TLB before it reuses the memory.
    pub fn unmap(&mut self, mem: &mut impl Tables, va: u64, pages: u64) -> Result<()> {
        check(va, pages)?;
        let (root, end) = (self.root, va + pages * PAGE);
        self.clear_in(mem, root, 3, va, end)?;
        if self.scratch {
            self.fill_null(mem, root, 3, va, end)?;
        }
        Ok(())
    }

    /// Maps `pages` pages at `va` to nothing: what a job writes there is dropped, what it reads
    /// is zero. Refuses a range that is mapped already.
    pub fn map_null(&mut self, mem: &mut impl Tables, va: u64, pages: u64) -> Result<()> {
        check(va, pages)?;
        let end = va + pages * PAGE;
        self.make_room(mem, va, end)?;
        self.fill_null(mem, self.root, 3, va, end)
    }

    /// The table below entry `i` of `table`, made if it is missing.
    fn child(&mut self, mem: &mut impl Tables, table: u64, i: usize) -> Result<u64> {
        let entry = mem.read(table, i);
        if entry & PRESENT != 0 {
            return Ok(entry & ADDR);
        }
        let next = mem
            .alloc()
            .ok_or(Error::Invalid("no memory for a page table"))?;
        self.pages.push(next);
        mem.write(table, i, next | ENTRY_FLAGS);
        Ok(next)
    }

    /// Whether anything is mapped in `[start, end)` below `table`.
    fn mapped_in(
        &mut self,
        mem: &mut impl Tables,
        table: u64,
        level: u32,
        start: u64,
        end: u64,
    ) -> bool {
        entries(level, start, end).any(|(i, from, to)| {
            let entry = mem.read(table, i);
            entry & PRESENT != 0
                && (level == 0
                    || entry & HUGE != 0
                    || self.mapped_in(mem, entry & ADDR, level - 1, from, to))
        })
    }

    /// Null entries for `[start, end)`: one entry where the range covers an entry's whole span.
    fn fill_null(
        &mut self,
        mem: &mut impl Tables,
        table: u64,
        level: u32,
        start: u64,
        end: u64,
    ) -> Result<()> {
        for (i, from, to) in entries(level, start, end) {
            if level <= MAX_HUGE_LEVEL && to - from == span(level) {
                mem.write(table, i, null_entry(level));
            } else {
                let next = self.child(mem, table, i)?;
                self.fill_null(mem, next, level - 1, from, to)?;
            }
        }
        Ok(())
    }

    /// Clears `[start, end)`. A null entry that is only partly inside is first replaced by a
    /// table of smaller null entries.
    fn clear_in(
        &mut self,
        mem: &mut impl Tables,
        table: u64,
        level: u32,
        start: u64,
        end: u64,
    ) -> Result<()> {
        for (i, from, to) in entries(level, start, end) {
            let entry = mem.read(table, i);
            if entry & PRESENT == 0 {
                continue;
            }
            if level == 0 || (entry & HUGE != 0 && to - from == span(level)) {
                mem.write(table, i, 0);
                continue;
            }
            let next = if entry & HUGE != 0 {
                // a 2 MiB or 1 GiB entry partly removed: first the same as a table of smaller ones
                let next = mem
                    .alloc()
                    .ok_or(Error::Invalid("no memory for a page table"))?;
                self.pages.push(next);
                for k in 0..512 {
                    let small = if entry & NULL != 0 {
                        null_entry(level - 1)
                    } else {
                        split_huge(entry, k)
                    };
                    mem.write(next, k as usize, small);
                }
                mem.write(table, i, next | ENTRY_FLAGS);
                next
            } else {
                entry & ADDR
            };
            self.clear_in(mem, next, level - 1, from, to)?;
        }
        Ok(())
    }

    /// Whether `va` is mapped to nothing.
    pub fn is_null(&mut self, mem: &mut impl Tables, va: u64) -> bool {
        let mut table = self.root;
        for level in (0..=3).rev() {
            let entry = mem.read(table, index(va, level));
            if entry & PRESENT == 0 {
                return false;
            }
            if level == 0 || entry & HUGE != 0 {
                return entry & NULL != 0;
            }
            table = entry & ADDR;
        }
        false
    }

    /// The entry that translates `va` and its level (0: 4 KiB, 1: 2 MiB, 2: 1 GiB), present or
    /// not: for reading what the GPU sees (cache attribute, null).
    pub fn entry(&mut self, mem: &mut impl Tables, va: u64) -> Option<(u64, u32)> {
        if va >= ADDRESS_SPACE {
            return None;
        }
        let mut table = self.root;
        for level in (0..=3).rev() {
            let entry = mem.read(table, index(va, level));
            if level == 0 || entry & PRESENT == 0 || entry & NULL != 0 || entry & HUGE != 0 {
                return Some((entry, level));
            }
            table = entry & ADDR;
        }
        None
    }

    /// The memory this space maps, as runs of 4 KiB pages `(first, last)` – page numbers of the
    /// memory (`address >> 12`), not of the GPU addresses – in the order of the GPU addresses,
    /// neighbours merged; null entries and holes left out. Each mapped page counts once per
    /// address it is mapped at. What the kernel takes out of the device's IOMMU domain when the
    /// space ends.
    pub fn mapped(&self, mem: &mut impl Tables) -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        collect(mem, self.root, 3, &mut out);
        out
    }

    /// The page of RAM mapped at `va`, if any.
    pub fn lookup(&mut self, mem: &mut impl Tables, va: u64) -> Option<u64> {
        if va >= ADDRESS_SPACE {
            return None;
        }
        let mut table = self.root;
        for level in (0..=3).rev() {
            let entry = mem.read(table, index(va, level));
            if entry & PRESENT == 0 || entry & NULL != 0 {
                return None;
            }
            if level == 0 {
                return (entry & DEVICE_MEMORY == 0).then_some(entry & ADDR);
            }
            if entry & HUGE != 0 {
                let base = entry & ADDR & !(span(level) - 1);
                return Some(base + (va & (span(level) - 1) & !(PAGE - 1)));
            }
            table = entry & ADDR;
        }
        None
    }
}

#[cfg(test)]
mod tests;
