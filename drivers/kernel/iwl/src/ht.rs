//! 802.11n (HT, "Wi-Fi 4"): the own capabilities in the association request, what the access
//! point offers (HT Capabilities and HT Operation elements), the channel of the link (20 or
//! 40 MHz) and the rate control for it. Block acknowledgement sessions are declined: frames go
//! and come one by one, at HT rates.

use crate::cmd::{AP_STA_ID, PHY_ID};
use crate::frame::{element, mgmt_header, FC_ACTION, FC_PROTECTED};
use crate::{put16, put32, Mac};
use alloc::vec::Vec;

/// Element id: HT Capabilities.
pub const EID_HT_CAP: u8 = 45;
/// Element id: HT Operation.
pub const EID_HT_OP: u8 = 61;

/// HT capability bits (the first two bytes of the element).
pub mod cap {
    /// LDPC coding is received.
    pub const LDPC: u16 = 1 << 0;
    /// 20 and 40 MHz.
    pub const WIDTH_40: u16 = 1 << 1;
    /// Spatial multiplexing power save (2 bits): 0 static, 1 dynamic, 3 disabled.
    pub const SMPS_SHIFT: u16 = 2;
    /// Short guard interval at 20 MHz.
    pub const SGI_20: u16 = 1 << 5;
    /// Short guard interval at 40 MHz.
    pub const SGI_40: u16 = 1 << 6;
    /// STBC is sent.
    pub const TX_STBC: u16 = 1 << 7;
    /// STBC is received (2 bits: number of streams).
    pub const RX_STBC: u16 = 3 << 8;
    /// DSSS/CCK in 40 MHz.
    pub const DSSS_CCK_40: u16 = 1 << 12;
}

/// Channel width of the link, in the firmware's numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 20 MHz
    W20 = 0,
    /// 40 MHz
    W40 = 1,
    /// 80 MHz (802.11ac, see [`crate::vht`])
    W80 = 2,
}

/// What an HT access point offers and how its channel lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HtPeer {
    /// Capability bits ([`cap`]).
    pub cap: u16,
    /// A-MPDU parameters: bits 0-1 length exponent, bits 2-4 minimum spacing.
    pub ampdu: u8,
    /// MCS it receives: one bit per MCS 0-7 with one stream, then with two streams.
    pub rx_mask: [u8; 2],
    /// Secondary channel: 1 above the primary one, -1 below, 0 none (20 MHz).
    pub secondary: i8,
    /// HT protection mode of the network (0 none, 1 non-member, 2 20 MHz, 3 mixed).
    pub protection: u8,
}

impl HtPeer {
    /// Reads the HT Capabilities and HT Operation elements of a beacon or association response.
    /// `None`: not an HT access point.
    pub fn parse(ies: &[u8]) -> Option<HtPeer> {
        let c = element(ies, EID_HT_CAP).filter(|c| c.len() >= 26)?;
        let o = element(ies, EID_HT_OP).filter(|o| o.len() >= 22)?;
        if c[3] == 0 {
            return None; // not even MCS 0-7
        }
        // the secondary channel counts only when the network really uses 40 MHz (bit 2)
        let secondary = match (o[1] & 3, o[1] & 4 != 0) {
            (1, true) => 1,
            (3, true) => -1,
            _ => 0,
        };
        Some(HtPeer { cap: u16::from_le_bytes([c[0], c[1]]), ampdu: c[2], rx_mask: [c[3], c[4]], secondary, protection: o[2] & 3 })
    }

    /// The width the link uses: 40 MHz when the access point does and allows it.
    pub fn width(&self) -> Width {
        if self.secondary != 0 && self.cap & cap::WIDTH_40 != 0 {
            Width::W40
        } else {
            Width::W20
        }
    }

    /// Position of the primary channel for `PHY_CONTEXT_CMD`: 4 when it lies above the centre.
    pub fn ctrl_pos(&self) -> u8 {
        if self.width() == Width::W40 && self.secondary < 0 {
            4
        } else {
            0
        }
    }

    /// The access point receives two spatial streams at once.
    pub fn mimo(&self) -> bool {
        self.rx_mask[1] != 0 && (self.cap >> cap::SMPS_SHIFT) & 3 != 0
    }

    /// Before a frame with two streams the access point wants an RTS (dynamic power save).
    pub fn mimo_protection(&self) -> bool {
        (self.cap >> cap::SMPS_SHIFT) & 3 == 1
    }

    /// `protection_flags` of the link (HT and 40 MHz protection) for the network's mode.
    pub fn link_protection(&self) -> u32 {
        match self.protection {
            1 | 3 => 0b110,
            2 if self.width() == Width::W40 => 0b110,
            _ => 0,
        }
    }

    /// Highest rate of the link in Mbit/s (for the status display).
    pub fn max_mbit(&self) -> u32 {
        let w40 = self.width() == Width::W40;
        let sgi = self.cap & if w40 { cap::SGI_40 } else { cap::SGI_20 } != 0;
        let one = match (w40, sgi) {
            (false, false) => 65,
            (false, true) => 72,
            (true, false) => 135,
            (true, true) => 150,
        };
        if self.mimo() {
            one * 2
        } else {
            one
        }
    }
}

/// The own HT Capabilities element (two streams, LDPC, STBC, short guard interval; 40 MHz when
/// `width_40`), whole with id and length.
pub fn capabilities(width_40: bool) -> Vec<u8> {
    let mut c = cap::LDPC | (3 << cap::SMPS_SHIFT) | cap::SGI_20 | cap::TX_STBC | (1 << 8) | cap::DSSS_CCK_40;
    if width_40 {
        c |= cap::WIDTH_40 | cap::SGI_40;
    }
    let mut e = alloc::vec![0u8; 28];
    e[0] = EID_HT_CAP;
    e[1] = 26;
    put16(&mut e, 2, c);
    e[4] = 0x17; // A-MPDU: up to 64 KiB, 4 µs between frames
    e[5] = 0xff; // MCS 0-7
    e[6] = 0xff; // MCS 8-15
    e[17] = 0x01; // the sent MCS set is defined (equal to the received one)
    e
}

/// `TLC_MNG_CONFIG_CMD` for an HT access point: the firmware picks among the legacy rates
/// `non_ht` and the MCS the access point receives.
pub fn tlc_config(p: &HtPeer, non_ht: u16) -> Vec<u8> {
    let mut b = alloc::vec![0u8; 44];
    put32(&mut b, 0, 1 << AP_STA_ID);
    put32(&mut b, 4, PHY_ID);
    b[8] = p.width() as u8;
    b[9] = 1; // mode HT
    b[10] = 3; // chains A+B
    if p.cap & cap::SGI_20 != 0 {
        b[11] |= 1 << Width::W20 as u8;
    }
    if p.cap & cap::SGI_40 != 0 && p.width() == Width::W40 {
        b[11] |= 1 << Width::W40 as u8;
    }
    let mut flags = 0u16;
    if p.cap & cap::RX_STBC != 0 {
        flags |= 1; // STBC
    }
    if p.cap & cap::LDPC != 0 {
        flags |= 2; // LDPC
    }
    put16(&mut b, 12, flags);
    put16(&mut b, 14, non_ht);
    put32(&mut b, 16, p.rx_mask[0] as u32); // one stream, up to 80 MHz
    if p.mimo() {
        put32(&mut b, 28, p.rx_mask[1] as u32); // two streams
    }
    put16(&mut b, 40, 3839); // longest MPDU
    b
}

/// A request of the access point to open a block acknowledgement session (ADDBA request in the
/// body of an action frame): dialog token, parameters, timeout.
pub fn addba_request(body: &[u8]) -> Option<(u8, [u8; 2], [u8; 2])> {
    match body {
        [3, 0, token, p0, p1, t0, t1, ..] => Some((*token, [*p0, *p1], [*t0, *t1])),
        _ => None,
    }
}

/// The answer that declines it (status 37): the access point goes on without aggregation.
pub fn addba_decline(bssid: Mac, sa: Mac, seq: u16, protected: bool, request: (u8, [u8; 2], [u8; 2])) -> Vec<u8> {
    let (token, params, timeout) = request;
    let fc = FC_ACTION | if protected { FC_PROTECTED } else { 0 };
    let mut f = mgmt_header(fc, bssid, sa, bssid, seq);
    f.extend_from_slice(&[3, 1, token, 37, 0, params[0], params[1], timeout[0], timeout[1]]);
    f
}
