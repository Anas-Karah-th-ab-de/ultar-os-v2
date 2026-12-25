//! # ultar-iommu - the arithmetic of Intel VT-d and AMD-Vi, without hardware
//!
//! **Area:** drivers, kernel part. The kernel's DMA protection (`kernel/ultar-kern/src/iommu.rs`)
//! builds second-level page tables that map memory 1:1 for devices. What those tables contain is
//! decided here, as pure functions the host can test:
//!
//! * [`normalize`] and [`Pages`]: which identity pages (4 KiB on level 1, 2 MiB on level 2) cover a
//!   set of memory regions **without reaching past them** – a 2 MiB page only where the whole
//!   2 MiB block lies inside one region, 4 KiB pages at unaligned edges. Holes, MMIO and reserved
//!   memory next to a region in the same 2 MiB block stay unmapped.
//! * [`context_entry`], [`domains_supported`], [`device_domain`]: the context entry of a device
//!   with its own domain id, and how many domain ids the units offer.
//! * [`outcome`]: the honest overall state of the remapping units – "complete" only when every unit
//!   the DMAR names translates.
//! * [`table`]: entering and removing identity pages in a second-level table and walking it, over
//!   any [`table::Memory`] (the kernel: physical pages; the tests: a map).
//! * [`space`]: the bookkeeping of one domain – which pages it maps and how many buffers use each,
//!   so a DMA buffer's pages leave the domain exactly when their last user is freed.
//! * [`inval`]: invalidating the context cache and the IOTLB – the register values, when a unit
//!   has **confirmed** an invalidation (busy bit clear and a granularity reported), and the
//!   quarantine that keeps memory away from the allocator until then (fail-closed).
//! * [`fault`]: the faults a unit records – decoding a record, a fixed ring for the interrupt
//!   handler and the reaction per device (logged, counted, bus mastering off in a storm).
//! * [`qi`]: queued invalidation – the descriptors, the ring and the wait for completion; the
//!   only invalidation units of version 6 and later offer.
//! * [`irte`]: interrupt remapping – table entries bound to one device's source id, the
//!   remappable message address, the fault reasons.
//! * [`gcmd`]: writing the global command register without switching a function off by accident.
//! * [`amd`]: AMD-Vi – the device table entries, commands, interrupt remapping entries and event
//!   log of an AMD IOMMU, and the IVRS parser (which unit translates which device, aliases, unity
//!   regions). The page tables are [`table`] with [`table::Format::AmdVi`].
//! * [`kontext`]: the entry that points a device at its domain against what the kernel wrote there.
//! * [`stop`]: devices whose DMA the kernel stopped and why, and what a device handle's teardown
//!   decides (buffers freed or kept, the device stopped as hung) – fail-closed.
//! * [`policy`]: whether a driver may bind on a machine **without** VT-d – locked on real
//!   hardware unless the owner allowed it on purpose, bound inside a virtual machine.
//!
//! Source: Intel Virtualization Technology for Directed I/O, Architecture Specification
//! (public): context entry (9.3), second-level paging entries (9.8), capability register (11.4.2),
//! fault recording registers (11.4.14).
//!
//! Everything is `no_std` and without `unsafe`; only [`space`], [`inval`], [`fault`] and [`stop`] use `alloc`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod amd;
pub mod fault;
pub mod gcmd;
pub mod hang;
pub mod inval;
pub mod irte;
pub mod kontext;
pub mod policy;
pub mod persist;
pub mod qi;
pub mod space;
pub mod stop;
pub mod table;

/// Size of a level-1 page (second-level page table entry).
pub const PAGE_4K: u64 = 0x1000;
/// Size of a level-2 large page (second-level page directory entry with PS = 1).
pub const PAGE_2M: u64 = 0x20_0000;

/// Bits 63:12 of a table entry that hold a physical address (the kernel uses at most 52 bits).
const ADDR_MASK: u64 = 0x000f_ffff_ffff_f000;

/// The size of one identity page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageSize {
    /// 4 KiB, a leaf on level 1.
    Small,
    /// 2 MiB, a leaf on level 2 (PS bit).
    Large,
}

impl PageSize {
    /// Bytes covered by one page of this size.
    pub fn bytes(self) -> u64 {
        match self {
            PageSize::Small => PAGE_4K,
            PageSize::Large => PAGE_2M,
        }
    }
}

/// One identity page: device address = physical address = `addr`, `size` bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Page {
    /// First byte (aligned to `size`).
    pub addr: u64,
    /// Page size.
    pub size: PageSize,
}

/// Prepares inclusive byte ranges `(first, last)` for [`Pages`]: every range is widened to whole
/// 4 KiB pages (the smallest unit a table can map; the firmware map and the RMRR of the DMAR are
/// page aligned anyway), cut at `limit` (exclusive: the highest address the table can translate
/// plus one), sorted, and ranges that overlap or touch are merged. Empty ranges (`last < first`)
/// and ranges at or above `limit` are dropped. Returns how many ranges are left at the start of
/// `r`; afterwards no two ranges share a 4 KiB page, so their pages never collide in a table.
pub fn normalize(r: &mut [(u64, u64)], limit: u64) -> usize {
    let top = limit & !(PAGE_4K - 1);
    let mut n = 0;
    for i in 0..r.len() {
        let (first, last) = r[i];
        if last < first || top == 0 {
            continue;
        }
        let first = first & !(PAGE_4K - 1);
        if first >= top {
            continue;
        }
        let last = (last | (PAGE_4K - 1)).min(top - 1);
        r[n] = (first, last);
        n += 1;
    }
    r[..n].sort_unstable();
    let mut m = 0;
    for i in 0..n {
        let (first, last) = r[i];
        if m > 0 && first <= r[m - 1].1.saturating_add(1) {
            r[m - 1].1 = r[m - 1].1.max(last);
        } else {
            r[m] = (first, last);
            m += 1;
        }
    }
    m
}

/// The identity pages that cover the 4 KiB pages of `first..=last` exactly: 2 MiB pages for the
/// 2 MiB blocks that lie wholly inside, 4 KiB pages for the rest. Nothing outside the range (after
/// widening `first` down and `last` up to 4 KiB page edges) is covered. Safe up to the end of the
/// address space (no overflow).
#[derive(Clone, Debug)]
pub struct Pages {
    cur: u64,
    last: u64,
    done: bool,
}

impl Pages {
    /// The pages for one inclusive byte range; empty when `last < first`.
    pub fn new(first: u64, last: u64) -> Self {
        Pages {
            cur: first & !(PAGE_4K - 1),
            last: last | (PAGE_4K - 1),
            done: last < first,
        }
    }
}

impl Iterator for Pages {
    type Item = Page;

    fn next(&mut self) -> Option<Page> {
        if self.done {
            return None;
        }
        let size = if self.cur.is_multiple_of(PAGE_2M) && self.last - self.cur >= PAGE_2M - 1 {
            PageSize::Large
        } else {
            PageSize::Small
        };
        let page = Page {
            addr: self.cur,
            size,
        };
        // cur + size - 1 <= last holds for both sizes (last ends a 4 KiB page): no overflow
        let end = self.cur + (size.bytes() - 1);
        if end >= self.last {
            self.done = true;
        } else {
            self.cur = end + 1;
        }
        Some(page)
    }
}

/// The 128-bit context entry (legacy format) for a device translated through the second-level
/// table at `slpt` in domain `did`: present, TT = 00 (untranslated requests only, through the
/// second level), address width `aw` (001 = 39 bits/3 levels, 010 = 48 bits/4 levels).
/// Returned as (low, high) 64-bit words.
pub fn context_entry(slpt: u64, did: u16, aw: u8) -> (u64, u64) {
    (
        (slpt & ADDR_MASK) | 1,
        ((did as u64) << 8) | (aw as u64 & 0b111),
    )
}

/// The domain id of a context entry (bits 87:72), the inverse of [`context_entry`].
pub fn context_did(high: u64) -> u16 {
    (high >> 8) as u16
}

/// How many domain ids a unit supports (CAP.ND, bits 2:0: 2^(4 + 2·ND)); ND 7 is reserved and
/// counted as the largest defined value (6, 65536 ids).
pub fn domains_supported(cap: u64) -> u32 {
    1 << (4 + 2 * (cap & 0b111).min(6))
}

/// The shared domain: every requester id that has no device of its own in the scan (hot-plugged
/// devices, DMA aliases, empty slots) uses it. Domain id 0 is never used (reserved when CAP.CM = 1).
pub const SHARED_DOMAIN: u16 = 1;

/// The domain id of the `index`-th device (counted from 0 in scan order) that gets a domain of its
/// own, or `None` when the units do not offer that many ids (`supported` = the smallest
/// [`domains_supported`] of all units, since the root table is shared): ids 2, 3, … after
/// [`SHARED_DOMAIN`].
pub fn device_domain(index: usize, supported: u32) -> Option<u16> {
    let did = index.checked_add(2)?;
    if did < supported as usize && did <= u16::MAX as usize {
        Some(did as u16)
    } else {
        None
    }
}

/// What the remapping units achieved together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Every unit the DMAR names translates.
    Complete,
    /// Some translate, at least one does not (failed, or more units than the kernel handles).
    Partial,
    /// None translates.
    Failed,
}

/// The overall state from `found` units in the DMAR and `on` of them switched on. "Complete" only
/// when every unit found is on – a unit the kernel did not even try (above its own limit) counts
/// as off.
pub fn outcome(found: usize, on: usize) -> Outcome {
    if on == 0 {
        Outcome::Failed
    } else if on >= found {
        Outcome::Complete
    } else {
        Outcome::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn pages(first: u64, last: u64) -> Vec<Page> {
        Pages::new(first, last).collect()
    }

    /// Every 4 KiB page the pages cover, as page numbers (for small address ranges).
    fn covered(p: &[Page]) -> Vec<u64> {
        let mut out = Vec::new();
        for pg in p {
            assert_eq!(
                pg.addr % pg.size.bytes(),
                0,
                "page not aligned to its size: {pg:?}"
            );
            let mut a = pg.addr;
            while a < pg.addr + pg.size.bytes() {
                out.push(a / PAGE_4K);
                a += PAGE_4K;
            }
        }
        out
    }

    /// The pages of a range cover exactly its 4 KiB pages, each once.
    fn exact(first: u64, last: u64) {
        let p = pages(first, last);
        let got = covered(&p);
        let want: Vec<u64> = (first / PAGE_4K..=last / PAGE_4K).collect();
        assert_eq!(got, want, "range {first:#x}..={last:#x}");
    }

    #[test]
    fn aligned_region_uses_large_pages_only() {
        let p = pages(2 * MIB, 6 * MIB - 1);
        assert_eq!(
            p,
            vec![
                Page {
                    addr: 2 * MIB,
                    size: PageSize::Large
                },
                Page {
                    addr: 4 * MIB,
                    size: PageSize::Large
                }
            ]
        );
    }

    #[test]
    fn unaligned_start_gets_small_pages_up_to_the_next_block() {
        // RAM from 1 MiB + 4 KiB: the hole below it in the same 2 MiB block stays unmapped
        let p = pages(MIB + PAGE_4K, 4 * MIB - 1);
        assert_eq!(p.first().unwrap().addr, MIB + PAGE_4K);
        assert!(p.iter().all(|pg| pg.addr >= MIB + PAGE_4K));
        assert_eq!(
            p.iter().filter(|pg| pg.size == PageSize::Small).count(),
            255
        );
        assert_eq!(
            p.last().unwrap(),
            &Page {
                addr: 2 * MIB,
                size: PageSize::Large
            }
        );
        exact(MIB + PAGE_4K, 4 * MIB - 1);
    }

    #[test]
    fn unaligned_end_gets_small_pages_after_the_last_block() {
        let p = pages(2 * MIB, 4 * MIB + 3 * PAGE_4K - 1);
        assert_eq!(
            p[0],
            Page {
                addr: 2 * MIB,
                size: PageSize::Large
            }
        );
        assert_eq!(p.len(), 1 + 3);
        assert_eq!(
            p.last().unwrap(),
            &Page {
                addr: 4 * MIB + 2 * PAGE_4K,
                size: PageSize::Small
            }
        );
        exact(2 * MIB, 4 * MIB + 3 * PAGE_4K - 1);
    }

    #[test]
    fn region_inside_one_block_never_gets_a_large_page() {
        let p = pages(2 * MIB + PAGE_4K, 4 * MIB - PAGE_4K - 1);
        assert!(p.iter().all(|pg| pg.size == PageSize::Small));
        exact(2 * MIB + PAGE_4K, 4 * MIB - PAGE_4K - 1);
    }

    #[test]
    fn tiny_regions() {
        // one page
        assert_eq!(
            pages(0x5000, 0x5fff),
            vec![Page {
                addr: 0x5000,
                size: PageSize::Small
            }]
        );
        // one byte: its whole 4 KiB page, nothing more
        assert_eq!(
            pages(0x5123, 0x5123),
            vec![Page {
                addr: 0x5000,
                size: PageSize::Small
            }]
        );
        // two bytes across a page edge: both pages
        assert_eq!(pages(0x5fff, 0x6000).len(), 2);
        // empty
        assert!(pages(0x6000, 0x5fff).is_empty());
    }

    #[test]
    fn many_unaligned_ranges_are_exact() {
        for &(f, l) in &[
            (0, 0),
            (0x1000, 0x9_ffff),
            (0x10_0000, 0x7fff_ffff),
            (0x1ff000, 0x401fff),
            (0x3_0000_0000, 0x3_0060_0fff),
        ] {
            let p = pages(f, l);
            assert_eq!(
                p.iter().map(|pg| pg.size.bytes()).sum::<u64>(),
                (l / PAGE_4K - f / PAGE_4K + 1) * PAGE_4K
            );
            if l - f < 64 * MIB {
                exact(f, l);
            }
        }
    }

    #[test]
    fn end_of_address_space_does_not_overflow() {
        let p = pages(u64::MAX - 3 * MIB + 1, u64::MAX);
        assert_eq!(p.iter().filter(|pg| pg.size == PageSize::Large).count(), 1);
        assert_eq!(p.iter().map(|pg| pg.size.bytes()).sum::<u64>(), 3 * MIB);
        assert_eq!(
            pages(u64::MAX, u64::MAX),
            vec![Page {
                addr: !0xfff,
                size: PageSize::Small
            }]
        );
    }

    #[test]
    fn normalize_merges_adjacent_and_overlapping_ranges() {
        // two halves of one 2 MiB block from two firmware regions: one large page after merging
        let mut r = [
            (3 * MIB, 4 * MIB - 1),
            (2 * MIB, 3 * MIB - 1),
            (8 * MIB, 9 * MIB - 1),
            (8 * MIB + 5, 8 * MIB + 9),
        ];
        let n = normalize(&mut r, 1 << 39);
        assert_eq!(&r[..n], &[(2 * MIB, 4 * MIB - 1), (8 * MIB, 9 * MIB - 1)]);
        assert_eq!(
            pages(r[0].0, r[0].1),
            vec![Page {
                addr: 2 * MIB,
                size: PageSize::Large
            }]
        );
    }

    #[test]
    fn normalize_keeps_a_gap_of_one_page() {
        let mut r = [(0x1000, 0x1fff), (0x3000, 0x3fff)];
        assert_eq!(normalize(&mut r, 1 << 39), 2);
        let all: Vec<u64> = r.iter().flat_map(|&(f, l)| covered(&pages(f, l))).collect();
        assert_eq!(all, vec![1, 3]);
    }

    #[test]
    fn normalize_widens_to_pages_and_merges_ranges_that_share_a_page() {
        let mut r = [(0x1000, 0x1800), (0x1900, 0x2fff)];
        let n = normalize(&mut r, 1 << 39);
        assert_eq!(&r[..n], &[(0x1000, 0x2fff)]);
    }

    #[test]
    fn normalize_cuts_at_the_limit_and_drops_empty_ranges() {
        let limit = 1u64 << 39;
        let mut r = [
            (limit - PAGE_4K, limit + 5 * MIB),
            (limit, limit + 1),
            (9, 3),
            (0, u64::MAX),
        ];
        let n = normalize(&mut r, limit);
        assert_eq!(&r[..n], &[(0, limit - 1)]);
        let mut r = [(0, u64::MAX)];
        assert_eq!(normalize(&mut r, u64::MAX), 1);
        assert_eq!(r[0], (0, 0xffff_ffff_ffff_efff));
        assert_eq!(normalize(&mut [(0, 5)], 0), 0);
    }

    #[test]
    fn normalized_ranges_never_share_a_page() {
        let mut r = [
            (0x5000, 0x20_5fff),
            (0x20_6000, 0x20_6fff),
            (0x40_0000, 0x7f_ffff),
            (0x20_0000, 0x3f_ffff),
            (0x90_0000, 0x90_0fff),
        ];
        let n = normalize(&mut r, 1 << 39);
        let mut all: Vec<u64> = r[..n]
            .iter()
            .flat_map(|&(f, l)| covered(&pages(f, l)))
            .collect();
        let len = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), len);
        // 0x5000..=0x7fffff merged, 0x900000 apart
        assert_eq!(&r[..n], &[(0x5000, 0x7f_ffff), (0x90_0000, 0x90_0fff)]);
    }

    #[test]
    fn context_entries_carry_their_domain() {
        let (lo, hi) = context_entry(0x1234_5000, 7, 0b010);
        assert_eq!(lo, 0x1234_5001);
        assert_eq!(hi, (7 << 8) | 0b010);
        assert_eq!(context_did(hi), 7);
        // bits below 12 of the table address never leak into the entry
        assert_eq!(context_entry(0x1234_5fff, 1, 0b001).0, 0x1234_5001);
        assert_eq!(context_did(context_entry(0, u16::MAX, 1).1), u16::MAX);
    }

    #[test]
    fn domain_ids_respect_the_unit() {
        assert_eq!(domains_supported(0), 16);
        assert_eq!(domains_supported(2), 256);
        assert_eq!(domains_supported(6), 65536);
        assert_eq!(domains_supported(7 | 0xff00), 65536);
        assert_eq!(device_domain(0, 16), Some(2));
        assert_eq!(device_domain(13, 16), Some(15));
        assert_eq!(device_domain(14, 16), None);
        assert_eq!(device_domain(65533, 65536), Some(65535));
        assert_eq!(device_domain(65534, 65536), None);
        assert_eq!(device_domain(usize::MAX, 65536), None);
        assert!((0..100)
            .filter_map(|i| device_domain(i, 256))
            .all(|d| d != 0 && d != SHARED_DOMAIN));
    }

    #[test]
    fn outcome_is_complete_only_with_every_unit_on() {
        assert_eq!(outcome(2, 2), Outcome::Complete);
        assert_eq!(outcome(2, 1), Outcome::Partial);
        assert_eq!(outcome(2, 0), Outcome::Failed);
        // more units than the kernel handles: the untried ones count as off
        assert_eq!(outcome(70, 64), Outcome::Partial);
        assert_eq!(outcome(0, 0), Outcome::Failed);
    }
}
