//! 802.11ax (HE, "Wi-Fi 6"), as far as it can be decided without the card: what an access point
//! offers (HE Capabilities and HE Operation elements, IEEE 802.11ax-2021 9.4.2.248 and
//! 9.4.2.249), how wide a link to it could be, and which rate would be the best on it.
//!
//! The driver does not announce 802.11ax and sends nothing with it. The firmware wants more for it
//! than for 802.11ac – link, MAC and rate control in other layouts, a 160 MHz channel – and no
//! trace of Linux doing that with this card exists yet; nothing here is a guess at those commands.
//! `/sys/kernel/ultar/wlan` names what an access point offers, so that a run on the device shows
//! what there is to gain.

use crate::frame::elements;
use crate::ht::{HtPeer, Width};
use alloc::vec::Vec;

/// Element id of the newer elements; the first byte of the body tells which.
const EID_EXTENSION: u8 = 255;
const EXT_HE_CAP: u8 = 35;
const EXT_HE_OP: u8 = 36;
/// Length of the fixed part of the capabilities (6 bytes MAC, 11 bytes PHY), then of a pair of maps.
const FIXED: usize = 17;
const MAPS: usize = 4;

/// Bits of the first byte of the PHY capabilities: widths in the 2.4 GHz band, in the others.
mod phy {
    pub const LOW_40: u8 = 1 << 1;
    pub const HIGH_80: u8 = 1 << 2;
    pub const HIGH_160: u8 = 1 << 3;
}

/// What an access point receives with one width: two bits per number of streams (0: MCS 0–7, 1:
/// 0–9, 2: 0–11, 3: not at all).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Map(u16);

impl Map {
    const NOTHING: Map = Map(0xffff);

    fn highest(self, streams: u8) -> Option<u8> {
        match (self.0 >> (2 * (streams - 1))) & 3 {
            0 => Some(7),
            1 => Some(9),
            2 => Some(11),
            _ => None,
        }
    }
}

/// An access point with 802.11ax.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HePeer {
    /// The widest link to it (MHz): what its network uses and it can receive.
    pub widest: u16,
    /// Its colour (1 to 63), by which stations tell its frames from a neighbour's; `None`: off.
    pub colour: Option<u8>,
    up_to_80: Map,
    at_160: Map,
}

/// A rate of 802.11ax, with the short guard interval (0.8 µs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    /// Width (MHz): 20, 40, 80 or 160.
    pub mhz: u16,
    /// Spatial streams.
    pub streams: u8,
    /// Modulation and coding, 0 to 11.
    pub mcs: u8,
}

impl Rate {
    /// In kbit/s: data subcarriers times bits per subcarrier times code rate, every 13.6 µs.
    pub fn kbit(self) -> u32 {
        let carriers = match self.mhz {
            20 => 234,
            40 => 468,
            80 => 980,
            _ => 1960,
        };
        // bits per subcarrier times code rate, in twelfths
        const BITS: [u32; 12] = [6, 12, 18, 24, 36, 48, 54, 60, 72, 80, 90, 100];
        let bits = BITS[usize::from(self.mcs.min(11))];
        carriers * bits * u32::from(self.streams) * 10_000 / (12 * 136)
    }
}

fn extension(ies: &[u8], which: u8) -> Option<&[u8]> {
    let mut found = elements(ies).filter(|(id, b)| *id == EID_EXTENSION && b.first() == Some(&which));
    found.next().map(|(_, b)| &b[1..])
}

/// How wide the network is, from the older operation elements (802.11ax adds none of its own below
/// 6 GHz): the second half of 40 MHz, then the blocks of 802.11ac. Two separate blocks of 80 MHz
/// count as one.
fn network_mhz(ies: &[u8]) -> u16 {
    let forty = HtPeer::parse(ies).is_some_and(|h| h.width() == Width::W40);
    let vht = crate::frame::element(ies, crate::vht::EID_VHT_OP).filter(|o| o.len() >= 3 && forty);
    match vht {
        Some(o) => match (o[0], o[1].abs_diff(o[2])) {
            (1, 8) if o[2] != 0 => 160,
            (2, _) => 160, // (older access points say it so)
            (1 | 3, _) => 80,
            _ => 40,
        },
        None if forty => 40,
        None => 20,
    }
}

impl HePeer {
    /// Reads a beacon's or an association response's elements; `low`: a network at 2.4 GHz.
    /// `None`: no 802.11ax, or a damaged element.
    pub fn parse(ies: &[u8], low: bool) -> Option<HePeer> {
        let c = extension(ies, EXT_HE_CAP)?;
        let widths = *c.get(6)?;
        let map = |at: usize| c.get(at..at + 2).map(|m| Map(u16::from_le_bytes([m[0], m[1]])));
        let up_to_80 = map(FIXED)?;
        // (each pair of maps: received, sent; the second pair is there only with 160 MHz)
        let at_160 = if widths & phy::HIGH_160 != 0 { map(FIXED + MAPS)? } else { Map::NOTHING };
        c.get(..FIXED + MAPS * if widths & phy::HIGH_160 != 0 { 2 } else { 1 })?;
        up_to_80.highest(1)?;
        let can = match (low, widths) {
            (true, w) if w & phy::LOW_40 != 0 => 40,
            (true, _) => 20,
            (false, w) if w & phy::HIGH_160 != 0 && at_160.highest(1).is_some() => 160,
            (false, w) if w & phy::HIGH_80 != 0 => 80,
            (false, _) => 20,
        };
        // parameters (3 bytes), then the colour: bit 7 switches it off
        let op = extension(ies, EXT_HE_OP).filter(|o| o.len() >= 6)?;
        let colour = Some(op[3] & 0x3f).filter(|&c| c != 0 && op[3] & 0x80 == 0);
        Some(HePeer { widest: network_mhz(ies).min(can), colour, up_to_80, at_160 })
    }

    /// Every rate it receives on a link that may be `most` MHz wide, with up to two streams (the
    /// card has two antennas).
    pub fn rates(&self, most: u16) -> Vec<Rate> {
        let widths = [20u16, 40, 80, 160].into_iter().filter(|&m| m <= most.min(self.widest));
        let sets = widths.flat_map(|mhz| [(mhz, 1u8), (mhz, 2)]);
        let highest = |mhz: u16, streams: u8| if mhz == 160 { self.at_160 } else { self.up_to_80 }.highest(streams);
        let of = |(mhz, streams): (u16, u8)| {
            let all = highest(mhz, streams).map_or(0..0, |h| 0..h + 1);
            all.map(move |mcs| Rate { mhz, streams, mcs })
        };
        sets.flat_map(of).collect()
    }

    /// The fastest of them; of two that are as fast, the narrower one.
    pub fn best(&self, most: u16) -> Option<Rate> {
        let all = self.rates(most);
        all.into_iter().max_by_key(|r| (r.kbit(), core::cmp::Reverse(r.mhz)))
    }
}

#[cfg(test)]
#[path = "tests_he.rs"]
mod tests;
