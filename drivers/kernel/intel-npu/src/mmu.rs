//! The NPU's MMU: an SMMUv3 inside the IP block. Every access of the NPU (its processor and its
//! DMA engines) is translated through a context: SSID 0 is the global context of the firmware,
//! SSID 1 a reserved context, SSID 2 and up are contexts of jobs.
//!
//! Layout as the Linux `ivpu` driver describes it (`ivpu_mmu.c`, `ivpu_mmu_context.c`): a linear
//! stream table with 4 entries (streams 0 and 3 are used), a context descriptor table with 256
//! entries, command and event queues of 16 entries, 4-level page tables with 4 KiB pages and
//! 48-bit addresses. Bit layouts follow the SMMUv3 architecture.

use crate::hw::{field, Hw};
use crate::mem::{Block, Mem, PAGE};
use crate::regs::*;
use crate::{Error, Result};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// Global context (firmware).
pub const SSID_GLOBAL: u32 = 0;
/// Reserved context (used by the firmware itself).
pub const SSID_RESERVED: u32 = 1;
/// First context of jobs.
pub const SSID_USER: u32 = 2;

const CDTAB_LOG2: u64 = 8;
const CD_SIZE: u64 = 64;
/// Pages of the context descriptor table (256 descriptors).
const CDTAB_PAGES: usize = ((CD_SIZE << CDTAB_LOG2) / PAGE) as usize;
const STE_SIZE: u64 = 64;
const STREAMS: [u64; 2] = [0, 3];
const Q_LOG2: u32 = 4;
const Q_WRAP: u32 = (1 << (Q_LOG2 + 1)) - 1;
const Q_IDX: u32 = (1 << Q_LOG2) - 1;
const CMD_SIZE: u64 = 16;
const EVT_SIZE: u64 = 32;
const REG_TIMEOUT_US: u32 = 10_000;
const QUEUE_TIMEOUT_US: u32 = 100_000;

const CMD_CFGI_ALL: u64 = 0x04;
const CMD_TLBI_NH_ASID: u64 = 0x11;
const CMD_TLBI_NSNH_ALL: u64 = 0x30;
const CMD_SYNC: u64 = 0x46;

const CR0_SMMUEN: u32 = 1 << 0;
const CR0_EVTQEN: u32 = 1 << 2;
const CR0_CMDQEN: u32 = 1 << 3;
const CR0_ATSCHK: u32 = 1 << 4;
const IRQ_GERROR_EN: u32 = 1 << 0;
const IRQ_EVTQ_EN: u32 = 1 << 2;

/// Page table entry: valid page with access flag, user, not global.
pub const PTE_MAPPED: u64 = (1 << 11) | (1 << 10) | (1 << 6) | 0b11;
/// Page table entry: read only.
pub const PTE_RO: u64 = 1 << 7;
/// Next-level table descriptor.
const PTE_TABLE: u64 = 0b11;
/// Address bits of an entry.
const PTE_ADDR: u64 = 0x000f_ffff_ffff_f000;
/// Highest NPU address + 1 (48 bits).
pub const VA_LIMIT: u64 = 1 << 48;

/// A fault the MMU reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// Event code (0x10 translation fault, 0x13 permission fault, ...).
    pub code: u8,
    /// Context of the access.
    pub ssid: u32,
    /// The raw record (four 64-bit words).
    pub raw: [u64; 4],
}

/// One context's 4-level page table.
pub struct PageTable {
    /// Physical address of the top level.
    pub pgd: u64,
    /// Lower-level tables by (level, address prefix).
    tables: BTreeMap<(u8, u64), u64>,
}

impl PageTable {
    /// An empty table.
    pub fn new(mem: &mut impl Mem) -> Result<PageTable> {
        let pgd = mem.alloc(1).ok_or(Error::NoMemory)?;
        Ok(PageTable {
            pgd,
            tables: BTreeMap::new(),
        })
    }

    /// The table of `level` (1 = second level ... 3 = last level) that covers `va`, created and
    /// linked into `parent` when missing. Tables are keyed by the address bits above their reach.
    fn below(&mut self, mem: &mut impl Mem, level: u8, va: u64, parent: u64) -> Result<u64> {
        let shift = 48 - 9 * level as u32;
        let key = (level, va >> shift);
        if let Some(t) = self.tables.get(&key) {
            return Ok(*t);
        }
        let t = mem.alloc(1).ok_or(Error::NoMemory)?;
        let idx = (va >> shift) & 0x1ff;
        mem.write_u64(parent + idx * 8, t | PTE_TABLE);
        self.tables.insert(key, t);
        Ok(t)
    }

    /// Maps the page at NPU address `va` to the physical page `pa` with entry bits `flags`.
    pub fn map(&mut self, mem: &mut impl Mem, va: u64, pa: u64, flags: u64) -> Result<()> {
        if !va.is_multiple_of(PAGE) || !pa.is_multiple_of(PAGE) || va >= VA_LIMIT {
            return Err(Error::Invalid("unaligned or out-of-range mapping"));
        }
        let pud = self.below(mem, 1, va, self.pgd)?;
        let pmd = self.below(mem, 2, va, pud)?;
        let pte = self.below(mem, 3, va, pmd)?;
        let idx = (va >> 12) & 0x1ff;
        mem.write_u64(pte + idx * 8, (pa & PTE_ADDR) | flags);
        Ok(())
    }

    /// Maps `pages` pages from `va` to the contiguous physical run at `pa`.
    pub fn map_run(
        &mut self,
        mem: &mut impl Mem,
        va: u64,
        pa: u64,
        pages: u64,
        flags: u64,
    ) -> Result<()> {
        for i in 0..pages {
            self.map(mem, va + i * PAGE, pa + i * PAGE, flags)?;
        }
        Ok(())
    }

    /// Removes the mapping of `va` (no error when there is none).
    pub fn unmap(&mut self, mem: &mut impl Mem, va: u64) {
        if let Some(pte) = self.tables.get(&(3, va >> 21)) {
            mem.write_u64(pte + ((va >> 12) & 0x1ff) * 8, 0);
        }
    }

    /// Where `va` points (physical page, entry bits), if mapped.
    pub fn lookup(&self, mem: &mut impl Mem, va: u64) -> Option<(u64, u64)> {
        let pte = *self.tables.get(&(3, va >> 21))?;
        let e = mem.read_u64(pte + ((va >> 12) & 0x1ff) * 8);
        (e & 1 == 1).then_some((e & PTE_ADDR, e & !PTE_ADDR))
    }

    /// Gives every page of the table back.
    pub fn free(self, mem: &mut impl Mem) {
        for t in self.tables.values() {
            mem.free(*t, 1);
        }
        mem.free(self.pgd, 1);
    }
}

/// The MMU's in-memory structures and queue positions.
pub struct Mmu {
    strtab: u64,
    cdtab: u64,
    cmdq: u64,
    evtq: u64,
    prod: u32,
    evt_cons: u32,
}

/// Bits `v` placed at `shift`.
const fn at(v: u64, shift: u32) -> u64 {
    v << shift
}

impl Mmu {
    /// Allocates the stream table, the context descriptor table and both queues.
    pub fn new(mem: &mut impl Mem) -> Result<Mmu> {
        let cdtab = mem.alloc(CDTAB_PAGES).ok_or(Error::NoMemory)?;
        let mut page = || mem.alloc(1).ok_or(Error::NoMemory);
        let (strtab, cmdq, evtq) = (page()?, page()?, page()?);
        Ok(Mmu {
            strtab,
            cdtab,
            cmdq,
            evtq,
            prod: 0,
            evt_cons: 0,
        })
    }

    /// Gives the structures back (the MMU must be off).
    pub fn free(self, mem: &mut impl Mem) {
        for p in [self.strtab, self.cmdq, self.evtq] {
            mem.free(p, 1);
        }
        mem.free(self.cdtab, CDTAB_PAGES);
    }

    /// Stream table entries of streams 0 and 3: stage-1 translation through the context table.
    pub fn link_streams(&self, mem: &mut impl Mem) {
        let s0 = at(5, 1) // stage-1 translation
            | at(CDTAB_LOG2, 59)
            | 1 // valid
            | (self.cdtab & 0x000f_ffff_ffff_ffc0);
        let s1 = at(2, 48) // unprivileged
            | at(2, 50) // data
            | at(2, 13) // CONT
            | (1 << 19) // MEV
            | (1 << 27); // stall disabled
        for sid in STREAMS {
            let e = self.strtab + sid * STE_SIZE;
            mem.write_u64(e + 8, s1);
            mem.write_u64(e, s0);
        }
    }

    /// Context descriptor of `ssid` for the page table at `pgd` (0 clears it).
    pub fn set_context(&self, mem: &mut impl Mem, ssid: u32, pgd: u64) -> Result<()> {
        if ssid as u64 >= 1 << CDTAB_LOG2 {
            return Err(Error::Invalid("context id out of range"));
        }
        let e = self.cdtab + ssid as u64 * CD_SIZE;
        let mut cd = [0u64; 4];
        if pgd != 0 {
            cd[0] = 16 // T0SZ: 48 bits
                | at(5, 32) // IPS: 48 bits
                | at(ssid as u64, 48) // ASID
                | (1 << 30) // EPD1
                | (1 << 41) // AArch64 tables
                | (1 << 45) // R
                | (1 << 47) // ASET
                | (1 << 31); // valid
            if ssid == SSID_GLOBAL || ssid == SSID_RESERVED {
                cd[0] |= 1 << 46; // a fault of the firmware aborts the access
            }
            cd[1] = pgd & 0x000f_ffff_ffff_fff0;
            cd[3] = 0x7444; // MAIR
        }
        for (i, v) in cd.iter().enumerate().skip(1) {
            mem.write_u64(e + 8 * i as u64, *v);
        }
        mem.write_u64(e, cd[0]);
        Ok(())
    }

    fn write_cr0(hw: &mut impl Hw, v: u32) -> Result<()> {
        hw.write(MMU_CR0, v);
        hw.poll(
            "MMU CR0 acknowledge",
            MMU_CR0ACK,
            u32::MAX,
            v,
            REG_TIMEOUT_US,
        )
        .map(|_| ())
    }

    fn write_irq_ctrl(hw: &mut impl Hw, v: u32) -> Result<()> {
        hw.write(MMU_IRQ_CTRL, v);
        hw.poll(
            "MMU interrupt acknowledge",
            MMU_IRQ_CTRLACK,
            u32::MAX,
            v,
            REG_TIMEOUT_US,
        )
        .map(|_| ())
    }

    fn queue_base(phys: u64) -> u64 {
        (1 << 62) | (phys & 0x000f_ffff_ffff_ffe0) | Q_LOG2 as u64
    }

    /// Queues one command (16 bytes).
    fn command(&mut self, mem: &mut impl Mem, d0: u64, d1: u64) {
        let mut b = Block::<16>::new();
        b.u64(0, d0);
        b.u64(8, d1);
        mem.write(self.cmdq + (self.prod & Q_IDX) as u64 * CMD_SIZE, &b.0);
        self.prod = (self.prod + 1) & Q_WRAP;
    }

    /// Queues SYNC, hands the queue to the MMU and waits until it consumed everything.
    fn sync(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        self.command(mem, CMD_SYNC, 0);
        hw.write(MMU_CMDQ_PROD, self.prod);
        let r = hw.poll(
            "MMU command queue",
            MMU_CMDQ_CONS,
            MMU_CMDQ_CONS_VAL,
            self.prod,
            QUEUE_TIMEOUT_US,
        );
        match r {
            Ok(_) => Ok(()),
            Err(Error::Timeout { last, .. }) if field(last, MMU_CMDQ_CONS_ERR) != 0 => {
                Err(Error::Check {
                    what: "MMU command error",
                    reg: MMU_CMDQ_CONS,
                    val: last,
                })
            }
            Err(e) => Err(e),
        }
    }

    /// Invalidates all configuration and translations (after table changes).
    pub fn invalidate_all(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        self.command(mem, CMD_CFGI_ALL, 0x1f);
        self.command(mem, CMD_TLBI_NSNH_ALL, 0);
        self.sync(hw, mem)
    }

    /// Invalidates the translations of one context (after its page table changed).
    pub fn invalidate_context(
        &mut self,
        hw: &mut impl Hw,
        mem: &mut impl Mem,
        ssid: u32,
    ) -> Result<()> {
        self.command(mem, CMD_TLBI_NH_ASID | at(ssid as u64, 48), 0);
        self.sync(hw, mem)
    }

    /// Resets and enables the MMU: queues, stream table, event queue, interrupts, translation.
    pub fn enable(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        mem.zero(self.cmdq, PAGE);
        mem.zero(self.evtq, PAGE);
        (self.prod, self.evt_cons) = (0, 0);
        Self::write_cr0(hw, 0)?;
        // tables and queues: inner shareable, write-back
        hw.write(
            MMU_CR1,
            (3 << 10) | (1 << 8) | (1 << 6) | (3 << 4) | (1 << 2) | 1,
        );
        hw.write64(
            MMU_STRTAB_BASE,
            (1 << 62) | (self.strtab & 0x000f_ffff_ffff_ffc0),
        );
        hw.write(MMU_STRTAB_BASE_CFG, 2); // linear, 4 entries
        hw.write64(MMU_CMDQ_BASE, Self::queue_base(self.cmdq));
        hw.write(MMU_CMDQ_PROD, 0);
        hw.write(MMU_CMDQ_CONS, 0);
        let mut cr0 = CR0_CMDQEN;
        Self::write_cr0(hw, cr0)?;
        self.invalidate_all(hw, mem)?;
        hw.write64(MMU_EVTQ_BASE, Self::queue_base(self.evtq));
        hw.write(MMU_EVTQ_PROD_SEC, 0);
        hw.write(MMU_EVTQ_CONS_SEC, 0);
        for bit in [CR0_EVTQEN, CR0_ATSCHK] {
            cr0 |= bit;
            Self::write_cr0(hw, cr0)?;
        }
        Self::write_irq_ctrl(hw, 0)?;
        Self::write_irq_ctrl(hw, IRQ_EVTQ_EN | IRQ_GERROR_EN)?;
        Self::write_cr0(hw, cr0 | CR0_SMMUEN)?;
        self.invalidate_all(hw, mem)
    }

    /// Turns translation off (before the NPU is powered down).
    pub fn disable(&mut self, hw: &mut impl Hw) -> Result<()> {
        Self::write_cr0(hw, 0)
    }

    /// Takes the events the MMU queued since the last call.
    pub fn events(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Vec<Event> {
        let mut out = Vec::new();
        let prod = hw.read(MMU_EVTQ_PROD_SEC);
        if prod == u32::MAX {
            return out;
        }
        while self.evt_cons != prod & Q_WRAP && out.len() < 16 {
            let e = self.evtq + (self.evt_cons & Q_IDX) as u64 * EVT_SIZE;
            let raw = [0, 8, 16, 24].map(|o| mem.read_u64(e + o));
            out.push(Event {
                code: raw[0] as u8,
                ssid: ((raw[0] >> 12) & 0xf_ffff) as u32,
                raw,
            });
            self.evt_cons = (self.evt_cons + 1) & Q_WRAP;
        }
        hw.write(MMU_EVTQ_CONS_SEC, self.evt_cons);
        out
    }

    /// What the MMU is and what it was given, for a failed start: the identification registers,
    /// the control register as taken over, and the first words of stream 3's entry and of the
    /// global context's descriptor as they stand in memory.
    pub fn state(&self, hw: &mut impl Hw, mem: &mut impl Mem) -> String {
        let ids = [MMU_IDR0, MMU_IDR1, MMU_IDR3, MMU_IDR5].map(|r| hw.read(r));
        let ste = self.strtab + 3 * STE_SIZE;
        let words = |mem: &mut dyn FnMut(u64) -> u64, at: u64| [0, 8, 16, 24].map(|o| mem(at + o));
        let mut read = |a: u64| mem.read_u64(a);
        let (ste, cd) = (words(&mut read, ste), words(&mut read, self.cdtab));
        alloc::format!(
            "IDR0/1/3/5 {ids:x?}, substream ids valid {:#x}, walker {:#x}, CR0ACK {:#x}, strtab {:#x} STE3 {ste:x?}, cdtab {:#x} CD0 {cd:x?}",
            hw.read(TBU_MMUSSIDV),
            hw.read(TCU_PTW_OVERRIDES),
            hw.read(MMU_CR0ACK),
            self.strtab,
            self.cdtab
        )
    }

    /// The global error register (0: none).
    pub fn global_errors(hw: &mut impl Hw) -> u32 {
        hw.read(MMU_GERROR)
    }
}
