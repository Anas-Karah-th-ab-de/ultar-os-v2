//! The parked start partition of an installation medium (`tools/release/esp-park.py`).
//!
//! On the medium the copy of the start partition (`ULTAR-EFI`) is parked: the first byte of its FAT
//! boot sector – the x86 jump, `0xEB` or `0xE9` – is inverted, so the firmware's FAT driver does not
//! mount it and the boot menu offers only the installer (`ULTAR-INSTALL`), not a second entry that
//! starts the A/B loader on a medium without an installed system. The installer copies the
//! partition and unparks the first byte of the copy ([`unpark`]).

/// The first bytes of a FAT boot sector (x86 jump).
pub const JUMPS: [u8; 2] = [0xEB, 0xE9];

/// The parked form of a boot sector's first byte, or `None` when it is no FAT jump.
pub fn park(first: u8) -> Option<u8> {
    JUMPS.contains(&first).then_some(first ^ 0xFF)
}

/// The original first byte of a parked boot sector, or `None` when it is not parked.
pub fn unpark(first: u8) -> Option<u8> {
    JUMPS.contains(&(first ^ 0xFF)).then_some(first ^ 0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn park_and_unpark_are_inverse_and_only_for_fat_jumps() {
        assert_eq!(park(0xEB), Some(0x14));
        assert_eq!(park(0xE9), Some(0x16));
        assert_eq!(unpark(0x14), Some(0xEB));
        assert_eq!(unpark(0x16), Some(0xE9));
        // an open FAT, nothing, or anything else stays as it is
        for b in [0xEB, 0xE9, 0x00, 0x49, 0x55] {
            assert_eq!(unpark(b), None);
        }
        assert_eq!(park(0x00), None);
        assert_eq!(park(0x14), None);
    }
}
