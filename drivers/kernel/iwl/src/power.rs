//! Power of the station: `MAC_PM_POWER_TABLE`, as the Linux driver (`iwlmld` power.c) sends it
//! for a station interface right after adding it and again once the access point's beacon timing
//! is known.
//!
//! As delivered the station is always awake (constantly awake mode, `CAM`): with power management
//! the access point holds frames for a dozing station until a beacon announces them, and a
//! firmware that dozes without the timing it needs misses them. A mini PC on mains power gains
//! nothing from dozing; incoming connections and the first answer after a pause must not wait.
//! A device on a battery may choose to save ([`mac_power`] with `saving`): 100 ms after the last
//! frame the firmware dozes between the beacons, and tells the access point so by itself.
//!
//! Layouts and flags: `fw/api/power.h` of the open Linux driver (version 3 in 20 bytes, before
//! that 40); what is sent while saving is what `iwlmld` sends by default.

use crate::cmd::{Id, MAC_ID};
use crate::{put16, put32};
use alloc::vec;
use alloc::vec::Vec;

/// `MAC_PM_POWER_TABLE` (a legacy command: sent in the long group like `POWER_TABLE_CMD`).
pub const MAC_POWER: Id = (0x1, 0xa9);
/// Its opcode, to look up the version the firmware names.
pub const MAC_POWER_OPCODE: u8 = 0xa9;
/// `POWER_KEEP_ALIVE_PERIOD_SEC` of the Linux driver: the shortest keep-alive period.
pub const KEEP_ALIVE_MIN_S: u16 = 25;
/// Length of the command from version 3 on (`CLIENT_PM_POWER_TABLE_S_VER_3`) …
const LEN_V3: usize = 20;
/// … and before (`VER_1`, `VER_2`): the same first 16 bytes, then U-APSD and snooze fields.
const LEN_V2: usize = 40;
/// `POWER_FLAGS_POWER_SAVE_ENA_MSK`: the interface may save power …
const MAY_SAVE: u16 = 1 << 0;
/// … `POWER_FLAGS_POWER_MANAGEMENT_ENA_MSK`: it dozes between the beacons …
const DOZES: u16 = 1 << 1;
/// … `POWER_FLAGS_ENABLE_SMPS_MSK` (from version 2 on): with one receiver while it waits.
const ONE_RECEIVER: u16 = 1 << 14;
/// So long after the last frame sent or received the station dozes (microseconds).
const IDLE_US: u32 = 100_000;

/// Keep-alive period in seconds as Linux computes it: three DTIM intervals (beacon interval in
/// TU times the DTIM period; 1 TU = 1024 µs), rounded up, at least [`KEEP_ALIVE_MIN_S`].
pub fn keep_alive_s(beacon_interval_tu: u16, dtim_period: u8) -> u16 {
    let us = 3 * dtim_period as u64 * beacon_interval_tu as u64 * 1024;
    us.div_ceil(1_000_000).clamp(KEEP_ALIVE_MIN_S as u64, u16::MAX as u64) as u16
}

/// `MAC_PM_POWER_TABLE` for the station. Not `saving`: always awake, no flag at all. The
/// keep-alive period counts either way: the firmware sends such frames whatever the power state,
/// Linux sets it always. `version`: the version the firmware names in its command list; as in
/// Linux, a firmware that names none gets the older, longer layout.
pub fn mac_power(saving: bool, keep_alive_s: u16, version: Option<u8>) -> Vec<u8> {
    let version = version.unwrap_or(0);
    let mut b = vec![0u8; if version >= 3 { LEN_V3 } else { LEN_V2 }];
    put32(&mut b, 0, MAC_ID);
    put16(&mut b, 6, keep_alive_s);
    if saving {
        put16(&mut b, 4, MAY_SAVE | DOZES | if version >= 2 { ONE_RECEIVER } else { 0 });
        put32(&mut b, 8, IDLE_US); // since the last frame received
        put32(&mut b, 12, IDLE_US); // since the last frame sent
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_alive_follows_linux() {
        // 100 TU, DTIM 1 or 3: three DTIM intervals are below a second - the floor holds
        assert_eq!(keep_alive_s(100, 1), 25);
        assert_eq!(keep_alive_s(100, 3), 25);
        // 1000 TU, DTIM 10: 30.72 s, rounded up
        assert_eq!(keep_alive_s(1000, 10), 31);
        // unknown timing (0) takes the floor; the largest values (3 × 255 × 65535 TU) fit
        assert_eq!(keep_alive_s(0, 0), 25);
        assert_eq!(keep_alive_s(u16::MAX, u8::MAX), 51_338);
    }

    #[test]
    fn awake_layout_per_version() {
        let v3 = mac_power(false, 25, Some(3));
        assert_eq!(v3.len(), 20);
        assert_eq!(&v3[..8], &[1, 0, 0, 0, 0, 0, 25, 0]);
        assert!(v3[8..].iter().all(|&b| b == 0));
        // version 2 and a firmware without the entry: 40 bytes, same head
        for v in [Some(2), Some(1), None] {
            let b = mac_power(false, 31, v);
            assert_eq!(b.len(), 40);
            assert_eq!(&b[..8], &[1, 0, 0, 0, 0, 0, 31, 0]);
            assert!(b[8..].iter().all(|&x| x == 0));
        }
    }

    #[test]
    fn who_saves_dozes_after_a_tenth_of_a_second() {
        // flags, keep-alive, 100 000 µs twice; nothing else is set
        let head = |flags: [u8; 2], s: u8| [&[1, 0, 0, 0], &flags[..], &[s, 0], &[0xa0, 0x86, 1, 0], &[0xa0, 0x86, 1, 0]].concat();
        for (version, len, flags) in [(Some(3), 20, [3, 0x40]), (Some(2), 40, [3, 0x40]), (Some(1), 40, [3, 0]), (None, 40, [3, 0])] {
            let b = mac_power(true, 25, version);
            assert_eq!(b.len(), len, "{version:?}");
            assert_eq!(&b[..16], &head(flags, 25)[..], "{version:?}");
            assert!(b[16..].iter().all(|&x| x == 0), "{version:?}");
        }
    }
}
