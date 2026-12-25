//! The Thunderbolt clock of a Type-C port on display 14. In Thunderbolt mode (a DisplayPort
//! tunnel through a USB4/Thunderbolt dock) the port's own C20 PHY belongs to the Thunderbolt
//! controller: the display engine programs no PHY register, it only selects the Thunderbolt PLL
//! as the DDI clock for the link rate and asks for it.
//!
//! Steps as in Linux' `intel_mtl_tbt_pll_enable` / `intel_mtl_tbt_pll_disable` and
//! `mtl_port_buf_ctl_io_selection` (`intel_cx0_phy.c`, `intel_ddi.c`, MIT). ASSUMPTION: the bit
//! positions (`TBT CLOCK Request/Ack`, the four `DDI Clock Select` values, `IO Select TBT`) were
//! written from memory of `intel_cx0_phy_regs.h` – no copy of that file was at hand, and nothing
//! of this module has run against hardware yet (it needs a dock; see
//! `docs/archiv/integration/intel-display.md`, "Thunderbolt mode").

use crate::error::{Error, Result};
use crate::hw::Hw;
use crate::regs::{ddi, port};

/// Longest wait for the clock acknowledge to follow the request, either way. Linux waits 100 µs
/// to enable and 10 µs to disable and only warns; here a missing acknowledge ends the attempt, so
/// the bound is wider.
pub const ACK_TIMEOUT_US: u32 = 1000;

/// `DDI Clock Select` value of the Thunderbolt PLL for link rate `rate` (kHz); `None` for a rate
/// that PLL does not offer on display 14.
pub const fn clock_select(rate: u32) -> Option<u32> {
    match rate {
        162_000 => Some(port::CLK_DDI_SELECT_TBT_162),
        270_000 => Some(port::CLK_DDI_SELECT_TBT_270),
        540_000 => Some(port::CLK_DDI_SELECT_TBT_540),
        810_000 => Some(port::CLK_DDI_SELECT_TBT_810),
        _ => None,
    }
}

/// The link rate (kHz) a `PORT_CLOCK_CTL` value selects from the Thunderbolt PLL, if it does.
pub const fn rate_of(clock_ctl: u32) -> Option<u32> {
    match clock_ctl & port::CLK_DDI_SELECT_MASK {
        port::CLK_DDI_SELECT_TBT_162 => Some(162_000),
        port::CLK_DDI_SELECT_TBT_270 => Some(270_000),
        port::CLK_DDI_SELECT_TBT_540 => Some(540_000),
        port::CLK_DDI_SELECT_TBT_810 => Some(810_000),
        _ => None,
    }
}

/// Whether the main link of Type-C port `p` is routed to the Thunderbolt controller (set by
/// [`enable_clock`], or by the firmware when it lit a monitor behind a dock).
pub fn selected<H: Hw>(hw: &mut H, p: u8) -> bool {
    port::is_tc(p) && hw.read(port::buf_ctl1(p)) & port::BUF1_IO_SELECT_TBT != 0
}

/// The link rate the Thunderbolt clock of port `p` runs at (`None`: not running).
pub fn read_rate<H: Hw>(hw: &mut H, p: u8) -> Option<u32> {
    let v = hw.read(port::clock_ctl(p));
    if v & port::CLK_TBT_ACK == 0 {
        return None;
    }
    rate_of(v)
}

/// Routes the main link of Type-C port `p` to the Thunderbolt controller and turns the
/// Thunderbolt clock on for `rate`. On error the caller turns the port off ([`disable_clock`]).
pub fn enable_clock<H: Hw>(hw: &mut H, p: u8, rate: u32) -> Result<()> {
    if !port::is_tc(p) {
        return Err(Error::NotSupported(
            "Thunderbolt on a port that is not Type-C",
        ));
    }
    let select = clock_select(rate).ok_or(Error::Invalid("link rate"))?;
    hw.rmw(port::buf_ctl1(p), 0, port::BUF1_IO_SELECT_TBT);
    // 1. clock muxes: the Thunderbolt PLL as DDI clock, forward clock on
    hw.rmw(
        port::clock_ctl(p),
        port::CLK_DDI_SELECT_MASK | port::CLK_FORWARD_UNGATE,
        select | port::CLK_FORWARD_UNGATE,
    );
    // 4./5. clock request and acknowledge
    hw.rmw(port::clock_ctl(p), 0, port::CLK_TBT_REQUEST);
    hw.wait_set(port::clock_ctl(p), port::CLK_TBT_ACK, ACK_TIMEOUT_US)?;
    // 7. DDI clock frequency
    hw.write(ddi::clk_valfreq(p), rate);
    Ok(())
}

/// Turns the Thunderbolt clock of port `p` off and gives the main link routing back (the reset
/// state: the port's own PHY). Every step runs; a missing acknowledge is returned.
pub fn disable_clock<H: Hw>(hw: &mut H, p: u8) -> Result<()> {
    hw.rmw(port::clock_ctl(p), port::CLK_TBT_REQUEST, 0);
    let off = hw
        .wait_clear(port::clock_ctl(p), port::CLK_TBT_ACK, ACK_TIMEOUT_US)
        .map(|_| ());
    hw.rmw(
        port::clock_ctl(p),
        port::CLK_DDI_SELECT_MASK | port::CLK_FORWARD_UNGATE,
        0,
    );
    hw.write(ddi::clk_valfreq(p), 0);
    // Linux leaves the selection for the next enable to set or clear; this driver's PHY path
    // never clears it, so it is cleared here (own choice)
    hw.rmw(port::buf_ctl1(p), port::BUF1_IO_SELECT_TBT, 0);
    off
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sim::Sim;
    use alloc::boxed::Box;

    pub(crate) const TC1: u8 = 3;

    /// The clock acknowledges of port `p` follow their requests: the Thunderbolt clock and (as
    /// `sim_phy` does, whose hook this replaces) the PHY's PLL and reference clock.
    pub(crate) fn clock_answers(s: &mut Sim, p: u8) {
        s.on_write(
            port::clock_ctl(p),
            Box::new(|regs, reg, v| {
                let mut n = v & !port::CLK_TBT_ACK;
                if v & port::CLK_TBT_REQUEST != 0 {
                    n |= port::CLK_TBT_ACK;
                }
                for l in 0..2 {
                    n &= !(port::clk_pll_ack(l) | port::clk_refclk_ack(l));
                    if v & port::clk_pll_request(l) != 0 {
                        n |= port::clk_pll_ack(l);
                    }
                    if v & port::clk_refclk_request(l) != 0 {
                        n |= port::clk_refclk_ack(l);
                    }
                }
                regs.insert(reg, n);
            }),
        );
    }

    #[test]
    fn clock_table() {
        for (rate, sel) in [
            (162_000, 0xc),
            (270_000, 0xd),
            (540_000, 0xe),
            (810_000, 0xf),
        ] {
            assert_eq!(clock_select(rate), Some(sel << 12));
            assert_eq!(rate_of(sel << 12 | port::CLK_FORWARD_UNGATE), Some(rate));
        }
        // UHBR and anything else: not from this PLL
        assert_eq!(clock_select(1_000_000), None);
        assert_eq!(clock_select(0), None);
        assert_eq!(rate_of(port::CLK_DDI_SELECT_MAXPCLK), None);
        assert_eq!(rate_of(0), None);
    }

    #[test]
    fn enable_and_disable() {
        let mut s = Sim::new();
        clock_answers(&mut s, TC1);
        assert!(!selected(&mut s, TC1));
        enable_clock(&mut s, TC1, 540_000).unwrap();
        assert!(selected(&mut s, TC1));
        assert_eq!(read_rate(&mut s, TC1), Some(540_000));
        assert_eq!(s.get(ddi::clk_valfreq(TC1)), 540_000);
        let clk = s.get(port::clock_ctl(TC1));
        assert!(clk & port::CLK_FORWARD_UNGATE != 0);
        // the port's own PHY is not asked for anything
        assert_eq!(
            clk & (port::clk_pll_request(0) | port::clk_refclk_request(0)),
            0
        );
        assert!(s.writes_to(port::msgbus_ctl(TC1, 0)).is_empty());
        disable_clock(&mut s, TC1).unwrap();
        assert!(!selected(&mut s, TC1));
        assert_eq!(read_rate(&mut s, TC1), None);
        assert_eq!(s.get(port::clock_ctl(TC1)), 0);
        assert_eq!(s.get(ddi::clk_valfreq(TC1)), 0);
    }

    #[test]
    fn a_clock_that_never_answers_times_out() {
        let mut s = Sim::new();
        let r = enable_clock(&mut s, TC1, 270_000);
        assert_eq!(
            r,
            Err(Error::Timeout {
                reg: port::clock_ctl(TC1),
                last: port::CLK_DDI_SELECT_TBT_270
                    | port::CLK_FORWARD_UNGATE
                    | port::CLK_TBT_REQUEST
            })
        );
        assert!(s.now_us() <= 2 * ACK_TIMEOUT_US as u64);
        // nothing was reported as running; turning off leaves no request behind
        assert_eq!(s.get(ddi::clk_valfreq(TC1)), 0);
        disable_clock(&mut s, TC1).unwrap();
        assert_eq!(s.get(port::clock_ctl(TC1)), 0);
        assert!(!selected(&mut s, TC1));
    }

    #[test]
    fn refused_requests_write_nothing() {
        let mut s = Sim::new();
        assert_eq!(
            enable_clock(&mut s, TC1, 1_000_000),
            Err(Error::Invalid("link rate"))
        );
        assert!(matches!(
            enable_clock(&mut s, 0, 270_000),
            Err(Error::NotSupported(_))
        ));
        assert!(s.writes.is_empty());
        // ports A/B have no Thunderbolt routing, whatever their register says
        s.set(port::buf_ctl1(0), u32::MAX);
        assert!(!selected(&mut s, 0));
    }

    #[test]
    fn a_clock_that_stays_on_is_reported() {
        let mut s = Sim::new();
        s.set(
            port::clock_ctl(TC1),
            port::CLK_TBT_REQUEST | port::CLK_TBT_ACK,
        );
        s.on_write(
            port::clock_ctl(TC1),
            Box::new(|regs, reg, v| {
                regs.insert(reg, v | port::CLK_TBT_ACK);
            }),
        );
        assert!(matches!(
            disable_clock(&mut s, TC1),
            Err(Error::Timeout { .. })
        ));
        // the remaining steps ran all the same
        assert_eq!(s.get(port::buf_ctl1(TC1)) & port::BUF1_IO_SELECT_TBT, 0);
        assert_eq!(s.get(port::clock_ctl(TC1)) & port::CLK_TBT_REQUEST, 0);
    }
}
