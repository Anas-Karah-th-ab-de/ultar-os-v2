//! Interrupt remapping (VT-d specification, chapter 5 and 9.10): with it, a device can no longer
//! pick an interrupt vector itself. Its message names an entry of a table the kernel owns (the
//! **handle**); the entry holds the vector, the target core and the **source id** of the one device
//! that may use it. A message from another device, a message in the old ("compatibility") format
//! or a handle without a present entry is blocked and recorded as a fault (finding K-02).
//!
//! The kernel gives every message vector its own entry: handle = vector (the vector pool hands
//! each vector to one device), so the table has [`ENTRIES`] entries in one 4 KiB page.
//!
//! Interrupt remapping table entry, remapped format (VT-d 9.10), 128 bits:
//!
//! | bits | field | value here |
//! |---|---|---|
//! | 0 | P (present) | 1 |
//! | 1 | FPD (fault processing disable) | 0 – blocked messages are recorded |
//! | 2 | DM (destination mode) | 0 – physical |
//! | 4 | TM (trigger mode) | 0 – edge |
//! | 7:5 | DLM (delivery mode) | 000 – fixed |
//! | 15 | IM (mode) | 0 – remapped |
//! | 23:16 | V (vector) | the vector |
//! | 63:32 | DST | xAPIC: APIC id in bits 47:40 |
//! | 79:64 | SID (source id) | bus 15:8, device 7:3, function 2:0 |
//! | 81:80 | SQ (source qualifier) | 00 – all 16 bits compared |
//! | 83:82 | SVT (source validation type) | 01 – verify SID with SQ |
//!
//! Message in remappable format (VT-d 5.1.2.2): address `0xFEE0_0000 | handle[14:0] << 5 |
//! 1 << 4 (interrupt format) | SHV << 3 | handle[15] << 2`, data 0 (no subhandle).

/// Entries in the table (one 4 KiB page; IRTA.S = 7 means 2^(7+1) entries).
pub const ENTRIES: usize = 256;
/// The IRTA size field for [`ENTRIES`].
pub const SIZE_FIELD: u64 = 7;

/// Interrupt Remapping Table Address register (offset from the unit's base).
pub const IRTA: u64 = 0xb8;

/// GCMD/GSTS bits: interrupt remapping enable / status.
pub const IRE: u32 = 1 << 25;
/// GCMD/GSTS bits: set interrupt remap table pointer / status.
pub const SIRTP: u32 = 1 << 24;
/// GCMD/GSTS bits: compatibility format interrupts (kept **off**: such messages are blocked).
pub const CFI: u32 = 1 << 23;

/// Whether the unit offers interrupt remapping (ECAP.IR, bit 3).
pub fn supported(ecap: u64) -> bool {
    ecap & (1 << 3) != 0
}

/// The IRTA value for a table page at physical `table`: [`ENTRIES`] entries, xAPIC mode (EIME 0).
pub fn irta(table: u64) -> u64 {
    (table & !0xfff) | SIZE_FIELD
}

/// The source id of `bus:dev.func`.
pub fn sid(bus: u8, dev: u8, func: u8) -> u16 {
    (bus as u16) << 8 | ((dev as u16) & 0x1f) << 3 | (func as u16) & 0x7
}

/// A present entry: `vector` to the core with xAPIC id `apic`, only for messages of `sid`.
pub fn entry(vector: u8, apic: u32, sid: u16) -> [u64; 2] {
    let low = 1 | (vector as u64) << 16 | ((apic & 0xff) as u64) << 40;
    let high = sid as u64 | 0b01 << 18;
    [low, high]
}

/// The message address of `handle` in remappable format (data 0).
pub fn msi_address(handle: u16) -> u32 {
    0xfee0_0000 | ((handle as u32) & 0x7fff) << 5 | 1 << 4 | ((handle as u32) >> 15 & 1) << 2
}

/// Fault reasons of interrupt remapping (VT-d 7.1.3, "interrupt remapping fault conditions").
pub fn fault_reason(code: u8) -> Option<&'static str> {
    Some(match code {
        0x20 => "reserved bits in the message",
        0x21 => "handle beyond the table",
        0x22 => "entry not present",
        0x23 => "table not readable",
        0x24 => "reserved bits in the entry",
        0x25 => "compatibility format blocked",
        0x26 => "source id does not match the entry",
        0x27 => "posted entry",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_carries_vector_target_and_source() {
        let [lo, hi] = entry(0x93, 2, sid(0, 4, 0));
        assert_eq!(lo & 1, 1, "present");
        assert_eq!(
            lo & 0b1111_1110,
            0,
            "fault processing on, physical, edge, fixed"
        );
        assert_eq!(lo >> 15 & 1, 0, "remapped mode");
        assert_eq!(lo >> 16 & 0xff, 0x93);
        assert_eq!(lo >> 40 & 0xff, 2);
        assert_eq!(hi & 0xffff, 0x20);
        assert_eq!(hi >> 16 & 0b11, 0, "all bits of the source id compared");
        assert_eq!(hi >> 18 & 0b11, 0b01, "source id verified");
    }

    #[test]
    fn source_ids_pack_bus_device_function() {
        assert_eq!(sid(0, 4, 0), 0x0020);
        assert_eq!(sid(0x3a, 0x1f, 7), 0x3aff);
    }

    #[test]
    fn remappable_addresses_carry_the_handle() {
        assert_eq!(msi_address(0), 0xfee0_0010);
        assert_eq!(msi_address(0x93), 0xfee0_0010 | 0x93 << 5);
        assert_eq!(msi_address(0x8001), 0xfee0_0010 | 1 << 5 | 1 << 2);
        // the format bit is what tells the unit it is no compatibility-format message
        assert_ne!(msi_address(5) & 1 << 4, 0);
    }

    #[test]
    fn the_table_fits_one_page() {
        assert_eq!(ENTRIES * 16, 4096);
        assert_eq!(1usize << (SIZE_FIELD + 1), ENTRIES);
        assert_eq!(irta(0x1234_5000), 0x1234_5007);
        assert!(supported(0b1000) && !supported(0b0111));
    }

    #[test]
    fn interrupt_fault_reasons_are_named() {
        assert_eq!(fault_reason(0x25), Some("compatibility format blocked"));
        assert_eq!(
            fault_reason(0x26),
            Some("source id does not match the entry")
        );
        assert_eq!(fault_reason(0x05), None);
    }
}
