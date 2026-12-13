//! Buffers in the NPU's address space: physical pages, mapped at an NPU address of one context.
//! A [`Region`] hands out addresses of one range in order (the driver keeps few, long-lived
//! buffers; job buffers are recycled by the caller).

use crate::ident::Range;
use crate::mem::{Mem, PAGE};
use crate::mmu::PageTable;
use crate::{Error, Result};

/// One buffer: `pages` contiguous physical pages at `phys`, seen by the NPU at `va`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer {
    /// NPU address.
    pub va: u64,
    /// Physical address.
    pub phys: u64,
    /// Size in pages.
    pub pages: u64,
}

impl Buffer {
    /// Size in bytes.
    pub fn size(&self) -> u64 {
        self.pages * PAGE
    }

    /// Physical address of the byte at NPU address `va`, if it lies in the buffer.
    pub fn phys_of(&self, va: u64, len: u64) -> Option<u64> {
        let off = va.checked_sub(self.va)?;
        (off.checked_add(len)? <= self.size()).then_some(self.phys + off)
    }
}

/// An address range of one context, handed out from the bottom.
pub struct Region {
    range: Range,
    next: u64,
}

impl Region {
    /// Hands out addresses of `range` (its start must be page aligned).
    pub fn new(range: Range) -> Region {
        Region {
            range,
            next: range.start,
        }
    }

    /// The range.
    pub fn range(&self) -> Range {
        self.range
    }

    /// The next `pages` pages of NPU address space, aligned to `align` bytes.
    pub fn take(&mut self, pages: u64, align: u64) -> Result<u64> {
        let va = self.next.next_multiple_of(align.max(PAGE));
        let end = va
            .checked_add(pages * PAGE)
            .filter(|e| *e <= self.range.end)
            .ok_or(Error::Invalid("NPU address range exhausted"))?;
        self.next = end;
        Ok(va)
    }

    /// Allocates `pages` zeroed pages and maps them read-write into `table` at the next address.
    pub fn buffer(
        &mut self,
        mem: &mut impl Mem,
        table: &mut PageTable,
        pages: u64,
    ) -> Result<Buffer> {
        let va = self.take(pages, PAGE)?;
        let phys = mem.alloc(pages as usize).ok_or(Error::NoMemory)?;
        table.map_run(mem, va, phys, pages, crate::mmu::PTE_MAPPED)?;
        Ok(Buffer { va, phys, pages })
    }
}

/// Maps `pages` pages at the fixed NPU address `va` (firmware run-time memory), allocated in
/// runs of at most `chunk` pages so that no huge contiguous block is needed. Returns the runs.
pub fn map_fixed(
    mem: &mut impl Mem,
    table: &mut PageTable,
    va: u64,
    pages: u64,
    chunk: u64,
) -> Result<alloc::vec::Vec<Buffer>> {
    let mut runs: alloc::vec::Vec<Buffer> = alloc::vec::Vec::new();
    let mut done = 0;
    while done < pages {
        let n = (pages - done).min(chunk);
        let Some(phys) = mem.alloc(n as usize) else {
            // the caller drops the page table; the pages go back here
            for r in &runs {
                mem.free(r.phys, r.pages as usize);
            }
            return Err(Error::NoMemory);
        };
        let b = Buffer {
            va: va + done * PAGE,
            phys,
            pages: n,
        };
        table.map_run(mem, b.va, b.phys, n, crate::mmu::PTE_MAPPED)?;
        runs.push(b);
        done += n;
    }
    Ok(runs)
}

/// Writes `data` at NPU address `va` into the runs of [`map_fixed`].
pub fn write_runs(mem: &mut impl Mem, runs: &[Buffer], va: u64, data: &[u8]) -> Result<()> {
    let mut done = 0usize;
    while done < data.len() {
        let at = va + done as u64;
        let run = runs
            .iter()
            .find(|r| r.phys_of(at, 1).is_some())
            .ok_or(Error::Invalid("write outside the mapped runs"))?;
        let room = (run.va + run.size() - at) as usize;
        let n = room.min(data.len() - done);
        let phys = run
            .phys_of(at, n as u64)
            .ok_or(Error::Invalid("run bounds"))?;
        mem.write(phys, &data[done..done + n]);
        done += n;
    }
    Ok(())
}
