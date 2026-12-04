//! C20 PHY PLL for HDMI TMDS (25.175–340 MHz without scrambling): the tuned tables for the common
//! clocks and the computed configuration for every other clock, the drive level and the vendor
//! register values.
//!
//! Licence note: the three tables, the computation (`intel_c20_compute_hdmi_tmds_pll`), the TX
//! configuration word and the drive level are taken from Linux' `intel_cx0_phy.c`,
//! `intel_cx0_phy_regs.h` and `intel_ddi_buf_trans.c` (Copyright © 2023 Intel Corporation, MIT
//! licence); they are hardware programming data published by Intel.

use super::c20::{self, C20Pll};

/// Lowest TMDS clock (kHz) the PLL makes.
pub const MIN_KHZ: u32 = 25_175;
/// Highest TMDS clock (kHz) without scrambling (HDMI 1.4 limit; above needs SCDC scrambling).
pub const MAX_KHZ: u32 = 340_000;

const fn table(m0: u16, m1: u16, m2: u16, m8: u16, m10: u16) -> C20Pll {
    C20Pll {
        tx: [0xbe88, 0x9800, 0x0000],
        cmn: [0x0500, 0x0005, 0x0000, 0x0000],
        mpllb: [m0, m1, m2, 0xbe40, 0, 0, 0x2200, 0x0001, m8, 0, m10],
    }
}

/// 27 MHz (480p/576p).
pub const HDMI_27_0: C20Pll = table(0xa0e0, 0x7d80, 0x0906, 0x8000, 0x0001);
/// 74.25 MHz (720p60, 1080i).
pub const HDMI_74_25: C20Pll = table(0x609a, 0x7d40, 0xca06, 0x5800, 0x0001);
/// 148.5 MHz (1080p60).
pub const HDMI_148_5: C20Pll = table(0x409a, 0x7d20, 0xca06, 0x5800, 0x0001);

/// TX configuration word 1 for a computed configuration (Arrow Lake-H / Meteor Lake-H: TX misc
/// 7, DCC calibration range 8, DCC bypass, termination 2).
pub const TX_CFG1_COMPUTED: u16 = 7 | (8 << 8) | (1 << 12) | (2 << 13);

const REF_HZ: u64 = 38_400_000;
const CLOCK_4999MHZ: u64 = 4_999_999_999;
const CLOCK_9999MHZ: u64 = 9_999_999_999;

/// The configuration computed for a TMDS clock of `khz` (`None` outside the PLL's range).
pub fn compute(khz: u32) -> Option<C20Pll> {
    if !(MIN_KHZ..=600_000).contains(&khz) {
        return None;
    }
    let datarate = u64::from(khz) * 1000 * 10;
    let tx_clk_div = (CLOCK_9999MHZ / datarate).ilog2() as u16;
    let shift = (CLOCK_4999MHZ * 256 / datarate).ilog2();
    let vco = (datarate << shift) >> 8;
    let multiplier = (vco << 28) / (REF_HZ >> 4);
    let mpll_multiplier = (2 * (multiplier >> 32)) as u16;
    let quot = ((multiplier >> 16) & 0xffff) as u16;
    let rem = (multiplier & 0xffff) as u16;
    let div_multiplier = ((vco * 16 + (datarate >> 1)) / datarate).min(255) as u16;
    let freq_vco: u16 = match vco {
        v if v <= 3_000_000_000 => 3,
        v if v <= 3_500_000_000 => 2,
        v if v <= 4_000_000_000 => 1,
        _ => 0,
    };
    Some(C20Pll {
        tx: [0xbe88, TX_CFG1_COMPUTED, 0],
        cmn: [0x0500, 0x0005, 0x0000, 0x0000],
        mpllb: [
            (tx_clk_div << 13) | (mpll_multiplier & 0xfff),
            (31 << 10) | (1 << 8) | div_multiplier,
            (freq_vco << 14) | (20 << 7) | 6,
            (2 << 14) | (30 << 7) | 28,
            0,
            0,
            (1 << 13) | (1 << 9),
            0xffff,
            quot,
            rem,
            1,
        ],
    })
}

/// The configuration for a TMDS clock of `khz` (8 bits per colour: TMDS clock = pixel clock):
/// a tuned table when one fits, else the computed one; `None` above [`MAX_KHZ`].
pub fn pll(khz: u32) -> Option<C20Pll> {
    if khz > MAX_KHZ {
        return None;
    }
    [HDMI_27_0, HDMI_74_25, HDMI_148_5]
        .into_iter()
        .find(|t| c20::port_clock(t).abs_diff(khz) <= 1)
        .or_else(|| compute(khz))
}

/// Drive level of HDMI (vswing, pre-cursor, post-cursor): the table's default entry.
pub const LEVEL: (u8, u8, u8) = (48, 0, 0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computed_74_25_matches_the_table_where_linux_derives_it() {
        let c = compute(74_250).unwrap();
        assert_eq!(c.mpllb[0], HDMI_74_25.mpllb[0]);
        assert_eq!(c.mpllb[1], HDMI_74_25.mpllb[1]);
        assert_eq!(c.mpllb[2], HDMI_74_25.mpllb[2]);
        assert_eq!(c.mpllb[8], HDMI_74_25.mpllb[8]);
        assert_eq!(c.mpllb[6], 0x2200);
        assert_eq!(c.tx[1], 0x5807);
    }

    #[test]
    fn every_configuration_makes_its_clock() {
        for t in [HDMI_27_0, HDMI_74_25, HDMI_148_5] {
            assert!(t.tx[0] & c20::USE_MPLLB != 0);
        }
        assert_eq!(c20::port_clock(&HDMI_27_0), 27_000);
        assert_eq!(c20::port_clock(&HDMI_148_5), 148_500);
        for khz in [
            25_175, 65_000, 106_500, 148_352, 241_500, 285_500, 332_750, 340_000,
        ] {
            let p = pll(khz).unwrap();
            let got = c20::port_clock(&p);
            assert!(got.abs_diff(khz) <= khz / 1000 + 1, "{khz}: {got}");
        }
    }

    #[test]
    fn tables_first_then_computed_and_nothing_above_the_limit() {
        assert_eq!(pll(148_500), Some(HDMI_148_5));
        assert_eq!(pll(74_250), Some(HDMI_74_25));
        assert_eq!(pll(65_000).unwrap().tx[1], TX_CFG1_COMPUTED);
        assert_eq!(pll(340_001), None);
        assert_eq!(pll(594_000), None);
        assert_eq!(pll(25_000), None);
        assert_eq!(compute(600_001), None);
    }
}
