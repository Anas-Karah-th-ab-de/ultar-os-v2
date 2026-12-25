//! 802.11ac (VHT, "Wi-Fi 5") on top of 802.11n: what the access point offers (VHT Capabilities
//! and VHT Operation elements), the own capabilities in the association request, the 80 MHz
//! channel and the rate control for it, and when a failed attempt falls back to 802.11n.
//!
//! Kept small on purpose: up to 80 MHz, two streams, MCS 0-9, short guard interval, LDPC. No
//! 160 MHz, no beamforming, and frames still go one by one (block acknowledgement sessions are
//! declined, see [`crate::ht`]) - the link rate rises, the net throughput only with aggregation.

use crate::cmd::{AP_STA_ID, PHY_ID};
use crate::frame::element;
use crate::ht::{cap as ht_cap, HtPeer, Width};
use crate::{put16, put32};
use alloc::vec::Vec;

/// Element id: VHT Capabilities.
pub const EID_VHT_CAP: u8 = 191;
/// Element id: VHT Operation.
pub const EID_VHT_OP: u8 = 192;

/// VHT capability bits (the first four bytes of the element).
pub mod cap {
    /// LDPC coding is received.
    pub const RX_LDPC: u32 = 1 << 4;
    /// Short guard interval at 80 MHz.
    pub const SGI_80: u32 = 1 << 5;
    /// STBC is sent.
    pub const TX_STBC: u32 = 1 << 7;
    /// STBC is received (3 bits: number of streams).
    pub const RX_STBC: u32 = 7 << 8;
}

/// Centre channels of the 80 MHz blocks of the 5 GHz band.
pub(crate) const CENTRES_80: [u8; 7] = [42, 58, 106, 122, 138, 155, 171];

/// What a VHT access point offers and where its 80 MHz block lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VhtPeer {
    /// Capability bits ([`cap`]).
    pub cap: u32,
    /// MCS it receives: two bits per number of streams (0: MCS 0-7, 1: 0-8, 2: 0-9, 3: none).
    pub rx_map: u16,
    /// Centre channel of the 80 MHz block the primary channel lies in; 0: the network stays at
    /// 20 or 40 MHz.
    pub centre: u8,
}

impl VhtPeer {
    /// Reads the VHT elements of a beacon or association response of an access point on the
    /// primary channel `primary`. `None`: not a VHT access point.
    pub fn parse(ies: &[u8], primary: u8) -> Option<VhtPeer> {
        let c = element(ies, EID_VHT_CAP).filter(|c| c.len() >= 12)?;
        let rx_map = u16::from_le_bytes([c[4], c[5]]);
        if rx_map & 3 == 3 {
            return None; // not even one stream
        }
        // Operation: width 1 is 80 MHz (or wider, then segment 0 is the 80 MHz block of the
        // primary channel). The block must be a real one that holds the primary channel.
        let centre = element(ies, EID_VHT_OP)
            .filter(|o| o.len() >= 5 && o[0] == 1)
            .map(|o| o[1])
            .filter(|s| CENTRES_80.contains(s) && matches!(primary.abs_diff(*s), 2 | 6))
            .unwrap_or(0);
        Some(VhtPeer { cap: u32::from_le_bytes([c[0], c[1], c[2], c[3]]), rx_map, centre })
    }

    /// The width the link uses: 80 MHz when the access point does (it then runs 40 MHz for
    /// 802.11n too), else the 802.11n width.
    pub fn width(&self, ht: &HtPeer) -> Width {
        if self.centre != 0 && ht.width() == Width::W40 {
            Width::W80
        } else {
            ht.width()
        }
    }

    /// Position of the primary channel in the 80 MHz block for `PHY_CONTEXT_CMD`: the distance
    /// from the centre in 20 MHz steps (0 or 1), plus 4 when it lies above the centre.
    pub fn ctrl_pos(&self, primary: u8) -> u8 {
        let step = primary.abs_diff(self.centre) / 4; // 2 channels -> 0, 6 -> 1
        if primary > self.centre {
            step | 4
        } else {
            step
        }
    }

    /// Spatial streams of the link (at most two; one when the access point saves power).
    pub fn streams(&self, ht: &HtPeer) -> usize {
        if ht.mimo() && (self.rx_map >> 2) & 3 != 3 {
            2
        } else {
            1
        }
    }

    /// Highest MCS the access point receives with `nss` streams (1 or 2).
    fn highest(&self, nss: usize) -> Option<u32> {
        match (self.rx_map >> (2 * (nss - 1))) & 3 {
            0 => Some(7),
            1 => Some(8),
            2 => Some(9),
            _ => None,
        }
    }

    /// The MCS bitmap of `nss` streams for the rate control (MCS 9 does not exist at 20 MHz).
    fn mcs_bits(&self, nss: usize, width: Width) -> u32 {
        let Some(h) = self.highest(nss) else { return 0 };
        let bits = (1u32 << (h + 1)) - 1;
        if width == Width::W20 {
            bits & !(1 << 9)
        } else {
            bits
        }
    }

    fn short_gi(&self, ht: &HtPeer, width: Width) -> bool {
        match width {
            Width::W20 => ht.cap & ht_cap::SGI_20 != 0,
            Width::W40 => ht.cap & ht_cap::SGI_40 != 0,
            Width::W80 => self.cap & cap::SGI_80 != 0,
        }
    }

    /// Highest rate of the link in Mbit/s (for the status display).
    pub fn max_mbit(&self, ht: &HtPeer) -> u32 {
        let width = self.width(ht);
        let nss = self.streams(ht);
        let mcs = (0..=9).rev().find(|m| self.mcs_bits(nss, width) & (1 << m) != 0).unwrap_or(0);
        // one stream, in 1/10 Mbit/s: long and short guard interval for MCS 7, 8, 9
        let table: [[u32; 2]; 3] = match width {
            Width::W20 => [[650, 722], [780, 867], [780, 867]],
            Width::W40 => [[1350, 1500], [1620, 1800], [1800, 2000]],
            Width::W80 => [[2925, 3250], [3510, 3900], [3900, 4333]],
        };
        let row = table[(mcs as usize).clamp(7, 9) - 7];
        row[self.short_gi(ht, width) as usize] * nss as u32 / 10
    }
}

/// The own VHT Capabilities element, whole with id and length: MPDUs up to 3895 bytes, up to
/// 80 MHz, LDPC, short guard interval at 80 MHz, STBC, two streams with MCS 0-9.
pub fn capabilities() -> Vec<u8> {
    let mut e = alloc::vec![0u8; 14];
    e[0] = EID_VHT_CAP;
    e[1] = 12;
    put32(&mut e, 2, cap::RX_LDPC | cap::SGI_80 | cap::TX_STBC | (1 << 8));
    put16(&mut e, 6, 0xfffa); // received: MCS 0-9 with one and two streams
    put16(&mut e, 10, 0xfffa); // sent: the same
    e
}

/// `TLC_MNG_CONFIG_CMD` for a VHT access point: the firmware picks among the legacy rates
/// `non_ht` and the VHT MCS the access point receives, up to the width of the link.
pub fn tlc_config(ht: &HtPeer, vht: &VhtPeer, non_ht: u16) -> Vec<u8> {
    let width = vht.width(ht);
    let mut b = alloc::vec![0u8; 44];
    put32(&mut b, 0, 1 << AP_STA_ID);
    put32(&mut b, 4, PHY_ID);
    b[8] = width as u8;
    b[9] = 2; // mode VHT
    b[10] = 3; // chains A+B
    for w in [Width::W20, Width::W40, Width::W80] {
        if w as u8 <= width as u8 && vht.short_gi(ht, w) {
            b[11] |= 1 << w as u8;
        }
    }
    let mut flags = 0u16;
    if vht.cap & cap::RX_STBC != 0 {
        flags |= 1; // STBC
    }
    if vht.cap & cap::RX_LDPC != 0 {
        flags |= 2; // LDPC
    }
    put16(&mut b, 12, flags);
    put16(&mut b, 14, non_ht);
    for nss in 1..=vht.streams(ht) {
        put32(&mut b, 16 + 12 * (nss - 1), vht.mcs_bits(nss, width)); // up to 80 MHz
    }
    let mpdu = match vht.cap & 3 {
        0 => 3895,
        1 => 7991,
        _ => 11454,
    };
    put16(&mut b, 40, mpdu); // longest MPDU
    b
}

/// Whether the next connection may use 802.11ac. A connection with it that never carried data
/// is followed by one attempt without; when that one works, 802.11ac stays off until the next
/// start (the access point and this station do not get along with it), else it is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Use it.
    Try,
    /// The last attempt with it failed: the next one goes without.
    SkipOnce,
    /// Off until the next start.
    Off,
}

impl Trust {
    /// The state after a connection ended. `with_vht`: it used 802.11ac; `skipped`: the access
    /// point offered it but this state held it back; `worked`: the port opened and data came in
    /// (`None`: too short to tell).
    pub fn after(self, with_vht: bool, skipped: bool, worked: Option<bool>) -> Trust {
        match (self, with_vht, skipped, worked) {
            (Trust::Off, ..) | (_, _, _, None) => self,
            (_, true, _, Some(false)) => Trust::SkipOnce,
            (_, true, _, Some(true)) => Trust::Try,
            (Trust::SkipOnce, false, true, Some(true)) => Trust::Off,
            (Trust::SkipOnce, false, true, Some(false)) => Trust::Try,
            _ => self,
        }
    }
}
