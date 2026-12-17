//! AMD-Vi (AMD I/O Virtualization Technology, specification 48882): what the kernel writes into
//! the device table, the command buffer and the interrupt remapping tables, how it reads the event
//! log, and which devices the firmware's IVRS table puts behind which unit.
//!
//! The kernel driver (`kernel/ultar-kern/src/iommu/amd.rs`) only moves these values between
//! memory and the unit's registers; every encoding and the whole IVRS parser are here, host-tested.
//!
//! Model (the same as for VT-d): every device of the PCI scan has a domain of its own (own domain
//! id, own I/O page table with only its DMA buffers and the unity ranges the firmware names for
//! it); every other device id gets the shared domain with only the unity ranges. Interrupts:
//! with remapping every device of the scan has a table of its own (index = vector); every other
//! device id is aborted – there is no format that bypasses the table.

use crate::fault::Fault;
use alloc::vec::Vec;

/// Device table base register (bits 51:12 the table, bits 8:0 its size in 4 KiB pages minus one).
pub const DEV_TABLE: u64 = 0x00;
/// Command buffer base register (bits 51:12, bits 59:56 log2 of the entries).
pub const CMD_BASE: u64 = 0x08;
/// Event log base register (bits 51:12, bits 59:56 log2 of the entries).
pub const EVT_BASE: u64 = 0x10;
/// Control register.
pub const CONTROL: u64 = 0x18;
/// Exclusion range base register: bit 0 ExEn lets the range bypass translation – always cleared.
pub const EXCL_BASE: u64 = 0x20;
/// Exclusion range limit register.
pub const EXCL_LIMIT: u64 = 0x28;
/// Extended feature register.
pub const EFR: u64 = 0x30;
/// Command buffer head pointer (byte offset, bits 18:4).
pub const CMD_HEAD: u64 = 0x2000;
/// Command buffer tail pointer.
pub const CMD_TAIL: u64 = 0x2008;
/// Event log head pointer.
pub const EVT_HEAD: u64 = 0x2010;
/// Event log tail pointer.
pub const EVT_TAIL: u64 = 0x2018;
/// Status register.
pub const STATUS: u64 = 0x2020;
/// Bytes of register space the kernel maps.
pub const MMIO_LEN: u64 = 0x4000;

/// Control: the unit translates.
pub const IOMMU_EN: u64 = 1 << 0;
/// Control: events are written to the log.
pub const EVT_LOG_EN: u64 = 1 << 2;
/// Control: a new event raises the unit's interrupt.
pub const EVT_INT_EN: u64 = 1 << 3;
/// Control: the unit's accesses to its tables snoop the caches.
pub const COHERENT: u64 = 1 << 10;
/// Control: the unit executes the command buffer.
pub const CMD_BUF_EN: u64 = 1 << 12;
/// Control: InvTimeOut = 1 s (bits 7:5 = 4) – an invalidation the device never answers ends in an
/// event instead of a stuck unit.
pub const INV_TIMEOUT_1S: u64 = 4 << 5;

/// Status: the event log overflowed (write 1 to clear).
pub const ST_EVT_OVERFLOW: u64 = 1 << 0;
/// Status: an event interrupt is pending (write 1 to clear).
pub const ST_EVT_INT: u64 = 1 << 1;
/// Status: a completion-wait interrupt is pending (write 1 to clear).
pub const ST_COMP_INT: u64 = 1 << 2;
/// Status: the unit is writing the event log.
pub const ST_EVT_RUN: u64 = 1 << 3;
/// Status: the unit is executing the command buffer.
pub const ST_CMD_RUN: u64 = 1 << 4;

/// EFR bit 6: the unit offers INVALIDATE_IOMMU_ALL.
pub const EFR_IA: u64 = 1 << 6;
/// Capability header (PCI capability of the unit, dword 0) bit 26: the unit may cache entries that
/// are not present – entering a page then needs an invalidation too.
pub const CAP_NP_CACHE: u32 = 1 << 26;

/// Device ids the device table covers (all of them: bus 0–255).
pub const DEVICES: usize = 65536;
/// Bytes of one device table entry.
pub const DTE_BYTES: u64 = 32;
/// 4 KiB pages of the device table (2 MiB).
pub const DEVTAB_PAGES: u64 = DEVICES as u64 * DTE_BYTES / 4096;
/// Entries of the command buffer as log2 (256 entries, one page).
pub const CMD_LOG2: u64 = 8;
/// Entries of the event log as log2 (4096 entries, 64 KiB).
pub const EVT_LOG2: u64 = 12;
/// Bytes of one command or event.
pub const ENTRY: u64 = 16;
/// Entries of a device's interrupt remapping table as log2: index = vector.
pub const IRT_LOG2: u64 = 8;
/// Depth of every I/O page table (4 levels, 48-bit device addresses; every unit offers it).
pub const LEVELS: u32 = 4;

/// The value of the device table base register.
pub const fn dev_table_reg(addr: u64) -> u64 {
    (addr & 0x000f_ffff_ffff_f000) | (DEVTAB_PAGES - 1)
}

/// The value of a ring base register (command buffer, event log) with 2^`log2` entries.
pub const fn ring_reg(addr: u64, log2: u64) -> u64 {
    (addr & 0x000f_ffff_ffff_f000) | (log2 << 56)
}

/// What a device may do with its interrupts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interrupts {
    /// Not remapped (IV = 0): messages pass as the device writes them. Only when the unit has no
    /// remapping at all.
    Pass,
    /// Every message of the device is aborted (IV = 1, IntCtl = 00).
    Abort,
    /// Remapped through the device's own table at this address (IV = 1, IntCtl = 10,
    /// 2^[`IRT_LOG2`] entries, 128-byte aligned).
    Remap(u64),
}

/// A device table entry (four 64-bit words). `table`: the root of the device's I/O page table
/// with its depth, or `None` – then every DMA of the device is aborted (translation valid, mode 0,
/// neither read nor write allowed). Never an entry with V = 0: that would let the device's DMA pass
/// untranslated.
pub const fn dte(table: Option<(u64, u32)>, domain: u16, irq: Interrupts) -> [u64; 4] {
    let mut q0 = 0b11; // V, TV
    if let Some((root, levels)) = table {
        q0 |= (root & 0x000f_ffff_ffff_f000) | ((levels as u64 & 7) << 9) | (1 << 61) | (1 << 62);
    }
    let q2 = match irq {
        Interrupts::Pass => 0,
        Interrupts::Abort => 1,
        Interrupts::Remap(t) => 1 | (IRT_LOG2 << 1) | (t & 0x000f_ffff_ffff_ffc0) | (0b10 << 60),
    };
    [q0, domain as u64, q2, 0]
}

/// COMPLETION_WAIT: when every earlier command is done, the unit stores `data` at `addr`.
pub const fn completion_wait(addr: u64, data: u64) -> [u64; 2] {
    [(addr & 0x000f_ffff_ffff_fff8) | 1 | (1 << 60), data]
}

/// INVALIDATE_DEVTAB_ENTRY of `devid`.
pub const fn inval_dte(devid: u16) -> [u64; 2] {
    [devid as u64 | (2 << 60), 0]
}

/// INVALIDATE_IOMMU_PAGES for every page of `domain` (S = 1, address all ones, PDE = 1).
pub const fn inval_domain(domain: u16) -> [u64; 2] {
    [((domain as u64) << 32) | (3 << 60), 0x7fff_ffff_ffff_f000 | 0b11]
}

/// INVALIDATE_INTERRUPT_TABLE of `devid`.
pub const fn inval_irt(devid: u16) -> [u64; 2] {
    [devid as u64 | (5 << 60), 0]
}

/// INVALIDATE_IOMMU_ALL (only where [`EFR_IA`] is set).
pub const fn inval_all() -> [u64; 2] {
    [8 << 60, 0]
}

/// The byte offset after `off` in a ring of 2^`log2` entries.
pub const fn ring_next(off: u64, log2: u64) -> u64 {
    (off + ENTRY) & ((ENTRY << log2) - 1)
}

/// An interrupt remapping table entry (32-bit format, no guest mode): fixed delivery, physical
/// destination `apic`, `vector`. `None` for an APIC id above 255 (the 32-bit format holds 8 bits;
/// the kernel then gives the device no message rather than a wrong one).
pub const fn irte(vector: u8, apic: u32) -> Option<u32> {
    if apic > 0xff {
        return None;
    }
    Some(1 | (apic << 8) | ((vector as u32) << 16))
}

/// The message a device with remapping writes: the interrupt window with the destination of the
/// entry (the unit takes the destination from the entry; written here too, so the address stays a
/// valid one), data = the index of the entry = the vector.
pub const fn msi(vector: u8, apic: u32) -> (u32, u32) {
    (0xfee0_0000 | ((apic & 0xff) << 12), vector as u32)
}

/// Device id of `bus:dev.func`.
pub const fn devid(bus: u8, dev: u8, func: u8) -> u16 {
    ((bus as u16) << 8) | (((dev as u16) & 0x1f) << 3) | (func as u16 & 7)
}

/// Event code: IO_PAGE_FAULT.
pub const IO_PAGE_FAULT: u8 = 0x2;
/// The reason code of a [`Fault`] made from an AMD-Vi event: this bit set, the event code below.
pub const REASON_AMD: u8 = 0x80;
/// Set in the reason code of a blocked interrupt message.
pub const REASON_INTERRUPT: u8 = 0x40;

/// One entry of the event log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Event {
    /// Event code (bits 63:60).
    pub code: u8,
    /// Requester (bits 15:0).
    pub devid: u16,
    /// IO_PAGE_FAULT: the domain (bits 47:32).
    pub domain: u16,
    /// The address (bits 127:64).
    pub addr: u64,
    /// IO_PAGE_FAULT: a write (RW, bit 53).
    pub write: bool,
    /// IO_PAGE_FAULT: an interrupt request (I, bit 51) to the interrupt window.
    pub interrupt: bool,
}

/// Decodes one event log entry; `None` for an entry the unit has not written (code 0).
pub fn event(lo: u64, hi: u64) -> Option<Event> {
    let code = (lo >> 60) as u8;
    if code == 0 {
        return None;
    }
    let page_fault = code == IO_PAGE_FAULT;
    Some(Event {
        code,
        devid: lo as u16,
        domain: if page_fault { (lo >> 32) as u16 } else { 0 },
        addr: hi,
        write: page_fault && lo & (1 << 53) != 0,
        interrupt: page_fault && lo & (1 << 51) != 0 && hi >> 20 == 0xfee,
    })
}

impl Event {
    /// The event as a fault record of the kernel's fault handling (counted per device, a storm
    /// stops the device).
    pub fn fault(&self) -> Fault {
        let mut reason = REASON_AMD | (self.code & 0xf);
        if self.interrupt {
            reason |= REASON_INTERRUPT;
        }
        Fault { sid: self.devid, addr: self.addr & !0xfff, reason, write: self.write }
    }
}

/// What a reason code made by [`Event::fault`] says; `None` for a VT-d reason.
pub fn reason(code: u8) -> Option<&'static str> {
    if code & REASON_AMD == 0 {
        return None;
    }
    if code & REASON_INTERRUPT != 0 {
        return Some("interrupt message blocked (no entry for it in the device's table)");
    }
    Some(match code & 0xf {
        0x1 => "illegal device table entry",
        0x2 => "page fault",
        0x3 => "device table hardware error",
        0x4 => "page table hardware error",
        0x5 => "illegal command",
        0x6 => "command hardware error",
        0x7 => "IOTLB invalidation timeout",
        0x8 => "invalid device request",
        _ => "other event",
    })
}

/// One IOMMU as the IVRS describes it (IVHD block): where its registers are, which device ids it
/// translates and which of them are seen under another id (aliases).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unit {
    /// Register base.
    pub base: u64,
    /// The unit's own PCI function.
    pub devid: u16,
    /// Offset of its capability block in its configuration space.
    pub cap: u16,
    /// PCI segment (the kernel drives segment 0).
    pub segment: u16,
    /// IVHD type the entries were taken from (0x10, 0x11 or 0x40).
    pub kind: u8,
    /// An ALL entry: every device id.
    pub all: bool,
    /// Device id ranges it translates (inclusive).
    pub ranges: Vec<(u16, u16)>,
    /// Device ids whose requests carry another id: (first, last, the id they carry).
    pub aliases: Vec<(u16, u16, u16)>,
    /// The firmware names an IOAPIC behind it (special entry, variety 1) – without one, interrupt
    /// remapping is not offered (the firmware does not describe the IOAPIC's requests).
    pub ioapic: bool,
}

impl Unit {
    /// Whether the unit translates `devid`.
    pub fn covers(&self, devid: u16) -> bool {
        self.all || self.ranges.iter().any(|&(f, l)| (f..=l).contains(&devid))
    }

    /// The id the requests of `devid` carry.
    pub fn alias(&self, devid: u16) -> u16 {
        self.aliases
            .iter()
            .find(|a| (a.0..=a.1).contains(&devid))
            .map_or(devid, |a| a.2)
    }
}

/// A memory region the firmware needs reachable (IVMD with unity or exclusion flag): the kernel
/// maps it 1:1 in the domains of the devices it names (as an RMRR with VT-d).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// First byte.
    pub first: u64,
    /// Last byte (inclusive).
    pub last: u64,
    /// Device ids it is for, or `None` for every device.
    pub devs: Option<(u16, u16)>,
}

impl Region {
    /// Whether the region is for `devid`.
    pub fn for_device(&self, devid: u16) -> bool {
        self.devs.is_none_or(|(f, l)| (f..=l).contains(&devid))
    }
}

/// What the kernel takes from the IVRS.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ivrs {
    /// The units, one per register base.
    pub units: Vec<Unit>,
    /// Unity and exclusion regions.
    pub regions: Vec<Region>,
}

fn u16_at(t: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(t.get(at..at + 2)?.try_into().ok()?))
}

fn u64_at(t: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(t.get(at..at + 8)?.try_into().ok()?))
}

/// Reads the IVRS table `t` (the whole table, header included). Every read stays inside the
/// table's own length and the length of each block; what cannot be read is left out (its devices
/// are then covered by no unit and stay locked). Several IVHD blocks for one unit (types 0x10, 0x11,
/// 0x40 describe the same unit for older and newer software): the highest type wins.
pub fn parse(t: &[u8]) -> Ivrs {
    let mut out = Ivrs::default();
    let len = u32::from_le_bytes(t.get(4..8).and_then(|b| b.try_into().ok()).unwrap_or([0; 4]));
    let t = &t[..(len as usize).min(t.len())];
    let mut off = 48;
    while off + 4 <= t.len() {
        let kind = t[off];
        let Some(blen) = u16_at(t, off + 2).map(usize::from) else { break };
        if blen < 4 || off + blen > t.len() {
            break;
        }
        let block = &t[off..off + blen];
        match kind {
            0x10 | 0x11 | 0x40 => {
                if let Some(u) = ivhd(block) {
                    match out.units.iter_mut().find(|x| x.base == u.base) {
                        Some(x) if x.kind < u.kind => *x = u,
                        Some(_) => {}
                        None => out.units.push(u),
                    }
                }
            }
            0x20..=0x22 => out.regions.extend(ivmd(block)),
            _ => {}
        }
        off += blen;
    }
    out
}

fn ivhd(b: &[u8]) -> Option<Unit> {
    let kind = b[0];
    let head = if kind == 0x10 { 24 } else { 40 };
    let base = u64_at(b, 8)?;
    if base == 0 || b.len() < head {
        return None;
    }
    let mut u = Unit {
        base,
        devid: u16_at(b, 4)?,
        cap: u16_at(b, 6)?,
        segment: u16_at(b, 16)?,
        kind,
        all: false,
        ranges: Vec::new(),
        aliases: Vec::new(),
        ioapic: false,
    };
    entries(&b[head..], &mut u);
    Some(u)
}

/// The device entries of an IVHD block (specification "IVHD device entries").
fn entries(e: &[u8], u: &mut Unit) {
    // a range that started (first id, the id its requests carry)
    let mut start: Option<(u16, Option<u16>)> = None;
    let mut off = 0;
    while off < e.len() {
        let kind = e[off];
        let size = match kind {
            0x00..=0x3f => 4,
            0x40..=0x7f => 8,
            0x80..=0xbf => 16,
            0xf0 => 22 + *e.get(off + 21).unwrap_or(&0xff) as usize,
            _ => break,
        };
        let Some(x) = e.get(off..off + size) else { break };
        let id = u16::from_le_bytes([x[1], x[2]]);
        match kind {
            0x01 => u.all = true,
            0x02 | 0x46 => u.ranges.push((id, id)),
            0x03 | 0x47 => start = Some((id, None)),
            0x42 => {
                let to = u16::from_le_bytes([x[5], x[6]]);
                u.ranges.push((id, id));
                u.aliases.push((id, id, to));
            }
            0x43 => start = Some((id, Some(u16::from_le_bytes([x[5], x[6]])))),
            0x04 => {
                if let Some((first, to)) = start.take().filter(|s| s.0 <= id) {
                    u.ranges.push((first, id));
                    if let Some(to) = to {
                        u.aliases.push((first, id, to));
                    }
                }
            }
            0x48 if x[7] == 1 => u.ioapic = true,
            _ => {}
        }
        off += size;
    }
}

fn ivmd(b: &[u8]) -> Option<Region> {
    let flags = *b.get(1)?;
    // unity (bit 0) or exclusion range (bit 3): the firmware needs the region reachable
    if flags & 0b1001 == 0 {
        return None;
    }
    let id = u16_at(b, 4)?;
    let first = u64_at(b, 16)?;
    let len = u64_at(b, 24)?;
    if len == 0 {
        return None;
    }
    let devs = match b[0] {
        0x20 => None,
        0x21 => Some((id, id)),
        _ => Some((id, u16_at(b, 6)?)),
    };
    Some(Region { first, last: first.checked_add(len - 1)?, devs })
}

#[cfg(test)]
mod tests;
