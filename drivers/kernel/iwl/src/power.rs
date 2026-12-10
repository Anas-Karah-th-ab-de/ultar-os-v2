//! Power of the station: `MAC_PM_POWER_TABLE`, as the Linux driver (`iwlmld` power.c) sends it
//! for a station interface right after adding it and again once the access point's beacon timing
//! is known.
//!
//! Ultar keeps the station always awake (constantly awake mode, `CAM`): with power management
//! the access point holds frames for a dozing station until a beacon announces them, and a
//! firmware that dozes without the timing it needs misses them. A mini PC on mains power gains
//! nothing from dozing; incoming connections and the first answer after a pause must not wait.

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
const LEN_V2: usize = 44;

/// Keep-alive period in seconds as Linux computes it: three DTIM intervals (beacon interval in
/// TU times the DTIM period; 1 TU = 1024 µs), rounded up, at least [`KEEP_ALIVE_MIN_S`].
pub fn keep_alive_s(beacon_interval_tu: u16, dtim_period: u8) -> u16 {
    let us = 3 * dtim_period as u64 * beacon_interval_tu as u64 * 1024;
    us.div_ceil(1_000_000).clamp(KEEP_ALIVE_MIN_S as u64, u16::MAX as u64) as u16
}

/// `MAC_PM_POWER_TABLE` for the station, always awake: neither `POWER_SAVE_ENA` nor
/// `POWER_MANAGEMENT_ENA` (flags 0), keep-alive frames every `keep_alive_s` seconds (the
/// firmware needs the period whatever the power state, Linux sets it always). `version`: the
/// version the firmware names in its command list; as in Linux, a firmware that names none gets
/// the older, longer layout.
pub fn mac_power_awake(keep_alive_s: u16, version: Option<u8>) -> Vec<u8> {
    let mut b = vec![0u8; if version.unwrap_or(0) >= 3 { LEN_V3 } else { LEN_V2 }];
    put32(&mut b, 0, MAC_ID);
    put16(&mut b, 6, keep_alive_s);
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
        let v3 = mac_power_awake(25, Some(3));
        assert_eq!(v3.len(), 20);
        assert_eq!(&v3[..8], &[1, 0, 0, 0, 0, 0, 25, 0]);
        assert!(v3[8..].iter().all(|&b| b == 0));
        // version 2 and a firmware without the entry: 44 bytes, same head
        for v in [Some(2), Some(1), None] {
            let b = mac_power_awake(31, v);
            assert_eq!(b.len(), 44);
            assert_eq!(&b[..8], &[1, 0, 0, 0, 0, 0, 31, 0]);
            assert!(b[8..].iter().all(|&x| x == 0));
        }
    }
}
