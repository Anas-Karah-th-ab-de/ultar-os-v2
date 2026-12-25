//! The C10 PHY of display 14 on ports A and B – where a notebook's built-in panel hangs: its PLL for DisplayPort and
//! the drive strengths. Lanes, resets and clocks are those of the C20 PHY ([`super::pll`]).
//!
//! PLL words, vendor registers and the order of the writes are those of Linux' `intel_cx0_phy.c` and
//! `intel_cx0_phy_regs.h` (MIT), without spread spectrum (there words 4 to 8 are 0).

use super::cx0::{self, BOTH_LANES};
use crate::error::Result;
use crate::hw::Hw;

/// First of the 20 PLL words; the common and the transmitter part.
const PLL: u16 = 0xc00;
const CMN: u16 = 0xc20;
const TX: u16 = 0xc30;
const CONTROL: u16 = 0xc70;
/// CONTROL: the message bus may reach the registers inside; lane 0 leads; take the new values.
const MSGBUS_ACCESS: u8 = 1 << 2;
const MASTER_LANE: u8 = 1 << 1;
const UPDATE: u8 = 1 << 0;
const CUSTOM_WIDTH: u16 = 0xd02;
/// CMN 3 and TX 1: transmitter boost and termination, bits 7:5.
const UPPER: u8 = 0xe0;
/// The reference clock's range and divider; the transmitters run from PLL B – the same at every rate.
const CMN_REFCLK: u8 = 0x21;
const TX_PLL_B: u8 = 0x10;

/// The PLL's words for one rate (reference 38.4 MHz).
#[derive(Debug, PartialEq, Eq)]
pub struct C10Pll {
    /// Port clock in kHz.
    pub rate: u32,
    words: [u8; 20],
}

const fn at(rate: u32, low: [u8; 4], high: [u8; 11]) -> C10Pll {
    let mut words = [0u8; 20];
    let mut i = 0;
    while i < 4 {
        words[i] = low[i];
        i += 1;
    }
    i = 0;
    while i < 11 {
        words[9 + i] = high[i];
        i += 1;
    }
    C10Pll { rate, words }
}

/// Every rate a built-in panel can name, ascending; 1.62, 2.7, 5.4 and 8.1 Gbit/s are those of DisplayPort itself.
pub const PLLS: [C10Pll; 9] = [
    at(162_000, [0xb4, 0, 0x30, 1], [1, 0, 0, 0xc0, 0, 0, 2, 0x84, 0x4f, 0xe5, 0x23]),
    at(216_000, [0x04, 0, 0xa2, 1], [1, 0, 0, 0x00, 0, 0, 2, 0x85, 0x0f, 0xe6, 0x23]),
    at(243_000, [0x34, 0, 0xda, 1], [1, 0, 0, 0x20, 0, 0, 2, 0x85, 0x8f, 0xe6, 0x23]),
    at(270_000, [0xf4, 0, 0xf8, 0], [1, 0, 0, 0xa0, 0, 0, 1, 0x84, 0x4f, 0xe5, 0x23]),
    at(324_000, [0xb4, 0, 0x30, 1], [1, 0, 0, 0xc0, 0, 0, 1, 0x85, 0x4f, 0xe6, 0x23]),
    at(432_000, [0x04, 0, 0xa2, 1], [1, 0, 0, 0x00, 0, 0, 1, 0x85, 0x0f, 0xe6, 0x23]),
    at(540_000, [0xf4, 0, 0xf8, 0], [1, 0, 0, 0xa0, 0, 0, 0, 0x84, 0x4f, 0xe5, 0x23]),
    at(675_000, [0xb4, 0, 0x3e, 1], [1, 0, 0, 0xc8, 0, 0, 0, 0x85, 0x8f, 0xe6, 0x23]),
    at(810_000, [0x34, 0, 0x84, 1], [1, 0, 0, 0xf0, 0, 0, 0, 0x84, 0x0f, 0xe5, 0x23]),
];

/// The PLL's words for the port clock `rate` (kHz).
pub fn table(rate: u32) -> Option<&'static C10Pll> {
    PLLS.iter().find(|p| p.rate == rate)
}

/// Lets the message bus reach the PHY's registers; [`take`] ends the change.
pub(super) fn open<H: Hw>(hw: &mut H, p: u8, owned: u8) -> Result<()> {
    cx0::rmw(hw, p, owned, CONTROL, 0, MSGBUS_ACCESS)
}

/// The PHY takes what was written.
pub(super) fn take<H: Hw>(hw: &mut H, p: u8, owned: u8) -> Result<()> {
    cx0::rmw(hw, p, owned, CONTROL, 0, UPDATE)
}

/// Writes the PLL's words; lane 0 leads and has them alone.
pub(super) fn program<H: Hw>(hw: &mut H, p: u8, pll: &C10Pll) -> Result<()> {
    open(hw, p, BOTH_LANES)?;
    cx0::rmw(hw, p, BOTH_LANES, CUSTOM_WIDTH, 0b11, 0)?;
    take(hw, p, BOTH_LANES)?;
    for (i, w) in (0u16..).zip(pll.words) {
        cx0::write(hw, p, 1, PLL + i, w, i % 4 == 0)?;
    }
    cx0::write(hw, p, 1, CMN, CMN_REFCLK, true)?;
    cx0::write(hw, p, 1, TX, TX_PLL_B, true)?;
    cx0::rmw(hw, p, 1, CONTROL, 0, MASTER_LANE | UPDATE)
}

/// Boost and termination of the transmitters: a panel sits on a short cable; a socket needs more at the two highest
/// rates (`strong`).
pub(super) fn boost<H: Hw>(hw: &mut H, p: u8, owned: u8, strong: bool) -> Result<()> {
    let (boost, term) = if strong { (5, 5) } else { (4, 2) };
    cx0::rmw(hw, p, owned, CMN + 3, UPPER, boost << 5)?;
    cx0::rmw(hw, p, owned, TX + 1, UPPER, term << 5)
}

/// (vswing, pre-cursor, post-cursor) per level, the order of `level_index`.
pub(super) const DP14_TRANS: [(u8, u8, u8); 10] = [
    (26, 0, 0),
    (33, 0, 6),
    (38, 0, 11),
    (43, 0, 19),
    (39, 0, 0),
    (45, 0, 7),
    (46, 0, 13),
    (46, 0, 0),
    (55, 0, 7),
    (62, 0, 0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phy::sim_phy;
    use crate::sim::Sim;

    /// The port clock the words stand for (Linux' `intel_c10pll_calc_port_clock`): every table above names its own.
    fn clock(p: &C10Pll) -> u64 {
        let w = |i: usize| u64::from(p.words[i]);
        let (quot, rem, den) = if w(0) & 0x10 != 0 {
            (w(12) << 8 | w(11), w(14) << 8 | w(13), w(10) << 8 | w(9))
        } else {
            (0, 0, 1)
        };
        let multiplier = ((w(3) & 0xf) << 8 | w(2)) / 2 + 16;
        let x = 38_400 * ((multiplier << 16) + quot) + 38_400 * rem / den;
        let by = 10u64 << ((w(15) & 7) + 16);
        (x + by / 2) / by
    }

    #[test]
    fn every_table_gives_its_rate() {
        for p in &PLLS {
            assert_eq!(clock(p), u64::from(p.rate), "{p:?}");
        }
        assert!(PLLS.windows(2).all(|w| w[0].rate < w[1].rate));
        assert_eq!(table(100_000), None);
    }

    #[test]
    fn lane_0_leads_and_has_the_words() {
        let mut s = Sim::new();
        let phy = sim_phy::attach(&mut s, 0);
        program(&mut s, 0, table(432_000).unwrap()).unwrap();
        let p = phy.borrow();
        let r = |lane, a| p.regs.get(&(lane, a)).copied();
        assert_eq!((r(0, 0xc00), r(0, 0xc02), r(0, 0xc13)), (Some(0x04), Some(0xa2), Some(0x23)));
        // no spread spectrum
        assert!((0xc04..=0xc08).all(|a| r(0, a) == Some(0)));
        assert_eq!((r(0, 0xc20), r(0, 0xc30)), (Some(0x21), Some(0x10)));
        assert_eq!(r(1, 0xc00), None);
        // lane 0: bus access, leading; the update bit is the PHY's to clear
        assert_eq!((r(0, 0xc70), r(1, 0xc70)), (Some(6), Some(4)));
    }

    #[test]
    fn a_panel_needs_less_than_a_socket() {
        let mut s = Sim::new();
        let phy = sim_phy::attach(&mut s, 0);
        phy.borrow_mut().regs.insert((0, 0xc23), 0x1f);
        boost(&mut s, 0, 1, false).unwrap();
        assert_eq!(phy.borrow().regs.get(&(0, 0xc23)), Some(&0x9f));
        assert_eq!(phy.borrow().regs.get(&(0, 0xc31)), Some(&0x40));
        boost(&mut s, 0, 1, true).unwrap();
        assert_eq!(phy.borrow().regs.get(&(0, 0xc23)), Some(&0xbf));
        assert_eq!(phy.borrow().regs.get(&(0, 0xc31)), Some(&0xa0));
    }
}
