//! The entry that points a device at its domain, compared with what the kernel wrote there ("wrong
//! domain", OFFEN-PLAN 7.27, `kernel/ultar-kern/src/iommu/kontext.rs`). A device whose entry names
//! another table reaches the buffers of another device, and its own are out of its reach; when both happen to
//! work on the same addresses nothing faults. So the kernel does not wait for a fault: it compares.

use crate::ADDR_MASK;

/// What is wrong with the entry of a device. Ordered by weight: a foreign table weighs most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Wrong {
    /// Another field (address width, translation type, permissions, interrupt table).
    Other,
    /// The right table under another domain id: invalidations of the domain miss the device.
    Domain,
    /// Not present: every access of the device faults (VT-d), or passes untranslated (AMD-Vi, V = 0).
    Absent,
    /// Another table: the device reaches what is mapped for somebody else.
    Table,
}

impl Wrong {
    /// A short text for the kernel log.
    pub fn text(self) -> &'static str {
        match self {
            Wrong::Other => "andere felder",
            Wrong::Domain => "fremde kennung",
            Wrong::Absent => "nicht vorhanden",
            Wrong::Table => "fremde tabelle",
        }
    }
}

/// Compares a VT-d context entry (legacy format, [`crate::context_entry`]).
pub fn vtd(found: [u64; 2], want: [u64; 2]) -> Option<Wrong> {
    if found == want {
        return None;
    }
    Some(if found[0] & 1 == 0 {
        Wrong::Absent
    } else if found[0] & ADDR_MASK != want[0] & ADDR_MASK {
        Wrong::Table
    } else if crate::context_did(found[1]) != crate::context_did(want[1]) {
        Wrong::Domain
    } else {
        Wrong::Other
    })
}

/// Compares an AMD-Vi device table entry ([`crate::amd::dte`]).
pub fn amd(found: [u64; 4], want: [u64; 4]) -> Option<Wrong> {
    if found == want {
        return None;
    }
    Some(if found[0] & 0b11 != 0b11 {
        Wrong::Absent
    } else if found[0] & ADDR_MASK != want[0] & ADDR_MASK {
        Wrong::Table
    } else if found[1] & 0xffff != want[1] & 0xffff {
        Wrong::Domain
    } else {
        Wrong::Other
    })
}

/// Compares a VT-d root entry: it must be present and point at the context table `ctx`.
pub fn root(found: u64, ctx: u64) -> Option<Wrong> {
    if found & 1 == 0 {
        Some(Wrong::Absent)
    } else if found & ADDR_MASK != ctx & ADDR_MASK {
        Some(Wrong::Table)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::amd::{dte, Interrupts};
    use crate::context_entry;

    fn entry(slpt: u64, did: u16) -> [u64; 2] {
        context_entry(slpt, did, 2).into()
    }

    #[test]
    fn the_entry_the_kernel_wrote_is_right() {
        assert_eq!(vtd(entry(0x1234_5000, 7), entry(0x1234_5000, 7)), None);
        let want = dte(Some((0x7000, 4)), 9, Interrupts::Remap(0x8000));
        assert_eq!(amd(want, want), None);
        assert_eq!(root(0xabc_d001, 0xabc_d000), None);
    }

    #[test]
    fn a_foreign_table_is_named_before_its_domain_id() {
        let want = entry(0x1234_5000, 7);
        assert_eq!(vtd(entry(0x6666_6000, 8), want), Some(Wrong::Table));
        assert_eq!(vtd(entry(0x1234_5000, 8), want), Some(Wrong::Domain));
        assert_eq!(vtd([0, 0], want), Some(Wrong::Absent));
        // present and the right table, but only 39 bits wide
        assert_eq!(vtd(context_entry(0x1234_5000, 7, 1).into(), want), Some(Wrong::Other));
        assert_eq!(root(0xabc_e001, 0xabc_d000), Some(Wrong::Table));
        assert_eq!(root(0xabc_d000, 0xabc_d000), Some(Wrong::Absent));
    }

    #[test]
    fn the_same_for_a_device_table_entry() {
        let want = dte(Some((0x7000, 4)), 9, Interrupts::Remap(0x8000));
        assert_eq!(amd(dte(Some((0x6000, 4)), 9, Interrupts::Remap(0x8000)), want), Some(Wrong::Table));
        assert_eq!(amd(dte(Some((0x7000, 4)), 3, Interrupts::Remap(0x8000)), want), Some(Wrong::Domain));
        // V = 0 lets the DMA of the device pass untranslated: never "right"
        assert_eq!(amd([0; 4], want), Some(Wrong::Absent));
        assert_eq!(amd(dte(Some((0x7000, 4)), 9, Interrupts::Pass), want), Some(Wrong::Other));
    }

    #[test]
    fn every_single_flipped_bit_is_noticed() {
        let want = entry(0x1234_5000, 7);
        for bit in 0..128 {
            let mut found = want;
            found[bit / 64] ^= 1 << (bit % 64);
            assert!(vtd(found, want).is_some(), "bit {bit}");
        }
        let want = dte(Some((0x7000, 4)), 9, Interrupts::Remap(0x8000));
        for bit in 0..256 {
            let mut found = want;
            found[bit / 64] ^= 1 << (bit % 64);
            assert!(amd(found, want).is_some(), "bit {bit}");
        }
    }
}
