//! DisplayPort configuration data (DPCD) of the sink: the addresses this driver uses (VESA DP 1.4
//! §2.9.3) and parsing of the receiver capabilities and the lane status.

use super::link::RATES;
use crate::error::{Error, Result};
use crate::phy::c10;

/// `DPCD_REV`.
pub const DPCD_REV: u32 = 0x000;
/// `SUPPORTED_LINK_RATES` of a built-in panel since eDP 1.4: up to eight words of 200 kHz, 0 ends the list.
pub const SUPPORTED_LINK_RATES: u32 = 0x010;
/// `LINK_BW_SET`.
pub const LINK_BW_SET: u32 = 0x100;
/// `LANE_COUNT_SET` (bit 7: enhanced framing).
pub const LANE_COUNT_SET: u32 = 0x101;
/// `TRAINING_PATTERN_SET`.
pub const TRAINING_PATTERN_SET: u32 = 0x102;
/// `TRAINING_LANE0_SET` (…3 follow).
pub const TRAINING_LANE0_SET: u32 = 0x103;
/// `DOWNSPREAD_CTRL`.
pub const DOWNSPREAD_CTRL: u32 = 0x107;
/// `MAIN_LINK_CHANNEL_CODING_SET` (1 = 8b/10b).
pub const CHANNEL_CODING_SET: u32 = 0x108;
/// `LINK_RATE_SET`: the place of a rate in `SUPPORTED_LINK_RATES`.
pub const LINK_RATE_SET: u32 = 0x115;
/// `SINK_COUNT`.
pub const SINK_COUNT: u32 = 0x200;
/// `LANE0_1_STATUS` (…`LANE2_3_STATUS`, `LANE_ALIGN_STATUS_UPDATED`, `SINK_STATUS`, `ADJUST_REQUEST_*` follow).
pub const LANE0_1_STATUS: u32 = 0x202;
/// `SET_POWER` (1 = D0, 2 = D3).
pub const SET_POWER: u32 = 0x600;
/// `EDP_DPCD_REV` of a built-in panel; [`EDP_14`]: eDP 1.4.
pub const EDP_DPCD_REV: u32 = 0x700;
/// See [`EDP_DPCD_REV`].
pub const EDP_14: u8 = 3;
/// Extended receiver capability field (DPCD 1.4: a copy of 0x000.. with the real values).
pub const EXTENDED_CAPS: u32 = 0x2200;

/// Pattern value for `TRAINING_PATTERN_SET`: off.
pub const TPS_OFF: u8 = 0;
/// TPS1.
pub const TPS1: u8 = 1;
/// TPS2.
pub const TPS2: u8 = 2;
/// TPS3.
pub const TPS3: u8 = 3;
/// TPS4 (no scrambling-disable bit with it).
pub const TPS4: u8 = 7;
/// Scrambling off (with TPS1..3).
pub const SCRAMBLING_DISABLE: u8 = 1 << 5;

/// Link rate of a `MAX_LINK_RATE`/`LINK_BW_SET` code in kHz of port clock (code × 27 000).
pub fn rate_from_code(code: u8) -> Option<u32> {
    matches!(code, 0x06 | 0x0a | 0x14 | 0x1e).then_some(code as u32 * 27_000)
}

/// The `LINK_BW_SET` code of a port clock in kHz.
pub fn code_from_rate(rate: u32) -> Option<u8> {
    match rate {
        162_000 => Some(0x06),
        270_000 => Some(0x0a),
        540_000 => Some(0x14),
        810_000 => Some(0x1e),
        _ => None,
    }
}

/// What the sink can do (from the first 16 bytes of DPCD).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// DPCD revision (0x12 = 1.2, 0x14 = 1.4).
    pub rev: u8,
    /// Highest link rate in kHz.
    pub max_rate: u32,
    /// Most lanes (1, 2, 4).
    pub max_lanes: u8,
    /// Enhanced framing.
    pub enhanced_framing: bool,
    /// TPS3 supported.
    pub tps3: bool,
    /// TPS4 supported.
    pub tps4: bool,
    /// Clock-recovery wait in µs and channel-equalisation wait in µs.
    pub aux_rd_interval_us: (u32, u32),
    /// The rates a built-in panel lists itself (port clock in kHz), each at its place in the list; 0: no such place,
    /// or a rate the PHY does not make.
    pub rates: [u32; 8],
    /// Bits per colour to send: 8, or 6 where the monitor's EDID says it has no more (built-in panels).
    pub bpc: u8,
}

impl Caps {
    /// Parses receiver capabilities.
    pub fn parse(d: &[u8; 16]) -> Result<Caps> {
        if d[0] == 0 || d[0] > 0x14 && d[0] != 0x20 {
            return Err(Error::Invalid("DPCD revision"));
        }
        let max_rate = rate_from_code(d[1]).ok_or(Error::Invalid("DPCD link rate"))?;
        let max_lanes = d[2] & 0x1f;
        if !matches!(max_lanes, 1 | 2 | 4) {
            return Err(Error::Invalid("DPCD lane count"));
        }
        let interval = d[0x0e] & 0x7f;
        let eq = match interval {
            0 => 400,
            n => (n as u32 * 4000).min(16_000),
        };
        Ok(Caps {
            rev: d[0],
            max_rate,
            max_lanes,
            enhanced_framing: d[2] & 0x80 != 0,
            tps3: d[2] & 0x40 != 0,
            tps4: d[3] & 0x80 != 0,
            aux_rd_interval_us: (
                if d[0] >= 0x14 || interval == 0 {
                    100
                } else {
                    eq
                },
                eq,
            ),
            rates: [0; 8],
            bpc: 8,
        })
    }

    /// As [`Caps::parse`] for a built-in panel that says eDP `rev` and lists the rates `list`
    /// ([`SUPPORTED_LINK_RATES`]). With a list the panel need not name a highest rate, and it is told the place of
    /// the rate in the list ([`LINK_RATE_SET`]).
    pub fn parse_panel(d: &[u8; 16], rev: u8, list: &[u8; 16]) -> Result<Caps> {
        let mut rates = [0u32; 8];
        let words = list.chunks_exact(2).map(|w| u16::from_le_bytes([w[0], w[1]]));
        for (r, w) in rates.iter_mut().zip(words.take_while(|w| *w != 0 && rev >= EDP_14)) {
            // 200 kHz per lane, ten bits per symbol
            let rate = u32::from(w) * 20;
            *r = c10::table(rate).map_or(0, |p| p.rate);
        }
        let best = rates.iter().copied().max().unwrap_or(0);
        if best == 0 {
            return Caps::parse(d);
        }
        let mut named = *d;
        named[1] = 0x06;
        let c = Caps::parse(&named)?;
        Ok(Caps { max_rate: best, rates, ..c })
    }

    /// The rates to choose from (0: none at that place): the panel's own, else those of DisplayPort.
    pub fn offers(&self) -> &[u32] {
        if self.rates == [0; 8] {
            &RATES
        } else {
            &self.rates
        }
    }

    /// The place of `rate` in the panel's own list.
    pub fn place(&self, rate: u32) -> Option<u8> {
        self.rates.iter().position(|r| *r == rate && rate != 0).map(|i| i as u8)
    }

    /// Whether byte 0x0e says that the extended capability field at 0x2200 holds the real values.
    pub fn has_extended(d: &[u8; 16]) -> bool {
        d[0x0e] & 0x80 != 0
    }
}

/// Lane status bits of one lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaneStatus {
    /// Clock recovery done.
    pub cr_done: bool,
    /// Channel equalisation done.
    pub eq_done: bool,
    /// Symbol lock.
    pub symbol_locked: bool,
}

/// Link status: bytes 0x202..=0x207.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkStatus {
    /// Lane status of lanes 0..4.
    pub lanes: [LaneStatus; 4],
    /// Inter-lane alignment done.
    pub aligned: bool,
    /// Requested (voltage swing, pre-emphasis) of lanes 0..4.
    pub adjust: [(u8, u8); 4],
}

impl LinkStatus {
    /// Parses the six status bytes from 0x202.
    pub fn parse(b: &[u8; 6]) -> LinkStatus {
        let mut s = LinkStatus {
            aligned: b[2] & 1 != 0,
            ..Default::default()
        };
        for l in 0..4 {
            let nib = b[l / 2] >> (4 * (l % 2));
            s.lanes[l] = LaneStatus {
                cr_done: nib & 1 != 0,
                eq_done: nib & 2 != 0,
                symbol_locked: nib & 4 != 0,
            };
            let adj = b[4 + l / 2] >> (4 * (l % 2));
            s.adjust[l] = (adj & 3, (adj >> 2) & 3);
        }
        s
    }

    /// Clock recovery done on the first `lanes` lanes.
    pub fn cr_ok(&self, lanes: u8) -> bool {
        self.lanes[..lanes as usize].iter().all(|l| l.cr_done)
    }

    /// Channel equalisation, symbol lock and alignment done on the first `lanes` lanes.
    pub fn eq_ok(&self, lanes: u8) -> bool {
        self.aligned
            && self.lanes[..lanes as usize]
                .iter()
                .all(|l| l.cr_done && l.eq_done && l.symbol_locked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beelink_monitor_caps() {
        // DPCD 1.2, HBR2, 4 lanes + enhanced framing + TPS3
        let mut d = [0u8; 16];
        d[..4].copy_from_slice(&[0x12, 0x14, 0xc4, 0x01]);
        let c = Caps::parse(&d).unwrap();
        assert_eq!(
            c,
            Caps {
                rev: 0x12,
                max_rate: 540_000,
                max_lanes: 4,
                enhanced_framing: true,
                tps3: true,
                tps4: false,
                aux_rd_interval_us: (100, 400),
                rates: [0; 8],
                bpc: 8
            }
        );
        d[0x0e] = 0x82;
        assert!(Caps::has_extended(&d));
        assert_eq!(Caps::parse(&d).unwrap().aux_rd_interval_us, (8000, 8000));
        d[0] = 0x14;
        d[3] = 0x81;
        let c4 = Caps::parse(&d).unwrap();
        assert!(c4.tps4);
        assert_eq!(c4.aux_rd_interval_us.0, 100);
    }

    #[test]
    fn a_panel_lists_its_rates() {
        // eDP 1.4: no highest rate named, 2.16, 2.0 (nobody makes it), 2.7 and 4.32 Gbit/s listed
        let mut d = [0u8; 16];
        d[..4].copy_from_slice(&[0x14, 0, 0xc4, 0x01]);
        let mut list = [0u8; 16];
        for (i, r) in [10_800u16, 10_000, 13_500, 21_600].iter().enumerate() {
            list[2 * i..2 * i + 2].copy_from_slice(&r.to_le_bytes());
        }
        let c = Caps::parse_panel(&d, EDP_14, &list).unwrap();
        assert_eq!(c.offers()[..5], [216_000, 0, 270_000, 432_000, 0]);
        assert_eq!((c.max_rate, c.max_lanes), (432_000, 4));
        assert_eq!((c.place(432_000), c.place(540_000), c.place(0)), (Some(3), None, None));
        // an older panel's bytes there mean nothing: the highest rate it names counts, and here it names none
        assert_eq!(Caps::parse_panel(&d, 2, &list), Err(Error::Invalid("DPCD link rate")));
        d[1] = 0x0a;
        let old = Caps::parse_panel(&d, 2, &list).unwrap();
        assert_eq!((old.offers(), old.max_rate, old.place(270_000)), (&RATES[..], 270_000, None));
        assert_eq!(Caps::parse_panel(&d, EDP_14, &[0; 16]), Caps::parse(&d));
    }

    #[test]
    fn bad_caps() {
        let mut d = [0u8; 16];
        assert_eq!(Caps::parse(&d), Err(Error::Invalid("DPCD revision")));
        d[0] = 0x12;
        d[1] = 0x07;
        assert_eq!(Caps::parse(&d), Err(Error::Invalid("DPCD link rate")));
        d[1] = 0x06;
        d[2] = 3;
        assert_eq!(Caps::parse(&d), Err(Error::Invalid("DPCD lane count")));
    }

    #[test]
    fn rates() {
        assert_eq!(rate_from_code(0x06), Some(162_000));
        assert_eq!(rate_from_code(0x1e), Some(810_000));
        assert_eq!(rate_from_code(0x07), None);
        for r in [162_000, 270_000, 540_000, 810_000] {
            assert_eq!(rate_from_code(code_from_rate(r).unwrap()), Some(r));
        }
        assert_eq!(code_from_rate(1), None);
    }

    #[test]
    fn link_status() {
        // lanes 0,1 fully trained, lane 2 CR only, lane 3 nothing; aligned; lane1 asks swing 2 pre 1
        let s = LinkStatus::parse(&[0x77, 0x01, 0x01, 0x00, 0x60, 0x00]);
        assert!(s.lanes[0].eq_done && s.lanes[1].symbol_locked);
        assert!(s.cr_ok(3) && !s.cr_ok(4));
        assert!(s.eq_ok(2) && !s.eq_ok(3));
        assert_eq!(s.adjust[1], (2, 1));
        assert_eq!(s.adjust[0], (0, 0));
        let unaligned = LinkStatus::parse(&[0x77, 0x77, 0x00, 0, 0, 0]);
        assert!(!unaligned.eq_ok(4));
    }
}
