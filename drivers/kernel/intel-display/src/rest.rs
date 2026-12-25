//! The display core at rest while every screen is off, and out of it again.
//!
//! * [`down`]: with no pipe running, the wells of the pipes, power well 2, the display buffer, the display clock and
//!   power well 1 go off in this order; then the deepest state follows ("DC9"), in which the display engine has no power
//!   at all.
//! * [`up`]: out of that state. What the registers of power well 1 held is lost: a cold start follows
//!   ([`crate::init::core_init`], which the hardware has proven) and a mode set.
//!
//! The states in between (DC5, DC6) are not used: they need Intel's DMC firmware, and they are entered only while a
//! panel that refreshes itself shows a still picture – no monitor at a socket does.
//!
//! Order and registers are those of Linux' `icl_display_core_uninit`, `bxt_cdclk_uninit_hw`, `hsw_power_well_disable`
//! and `bxt_enable_dc9` (6.12, MIT).

use crate::clocks;
use crate::error::{Error, Result};
use crate::hw::Hw;
use crate::init::HOLD_PG1_LATCHES;
use crate::power::{self, Well, DBUF_CTL, DBUF_POWER_REQUEST, DBUF_POWER_STATE, DC_STATE_EN, PWR_WELL_CTL2};
use crate::regs::{self, TRANSCONF, TRANSCONF_STATE};

/// `HSW_PWR_WELL_CTL1`: the wells the firmware asked for; one stays on as long as anybody asks.
const PWR_WELL_FIRMWARE: u32 = 0x45400;
/// `DC_STATE_EN`: no power at all.
pub const DC9: u32 = 1 << 3;

/// Nobody asks for well `w` any more. Another agent (remote management) may keep it on: that is no error.
fn well_off<H: Hw>(hw: &mut H, w: Well) {
    hw.rmw(PWR_WELL_CTL2, w.req(), 0);
    hw.rmw(PWR_WELL_FIRMWARE, w.req(), 0);
    let _ = hw.wait_clear(PWR_WELL_CTL2, w.state(), 1000);
}

/// Puts the display core to rest. An error means nothing was switched off yet (a pipe runs) or the hardware did not
/// follow; [`up`] and a cold start bring it back in both cases.
pub fn down<H: Hw>(hw: &mut H, pipes: u8) -> Result<()> {
    if (0..pipes).any(|p| hw.read(regs::pipe(p, TRANSCONF)) & TRANSCONF_STATE != 0) {
        return Err(Error::Invalid("a pipe still runs"));
    }
    power::disable_dc_states(hw);
    (0..pipes).rev().for_each(|p| well_off(hw, Well::Pipe(p)));
    well_off(hw, Well::Pw2);
    for slice in DBUF_CTL {
        hw.rmw(slice, DBUF_POWER_REQUEST, 0);
        hw.wait_clear(slice, DBUF_POWER_STATE, 1000)?;
    }
    clocks::cdclk_off(hw)?;
    hw.rmw(DC_STATE_EN, 0, HOLD_PG1_LATCHES);
    well_off(hw, Well::Pw1);
    hw.rmw(DC_STATE_EN, 0, DC9);
    Ok(())
}

/// Out of the rest; [`crate::init::core_init`] comes next.
pub fn up<H: Hw>(hw: &mut H) {
    hw.rmw(DC_STATE_EN, DC9, 0);
    // (posted, and the engine needs a moment)
    hw.read(DC_STATE_EN);
    hw.delay_us(10);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdclk::{CDCLK_CTL, DE_PLL_ENABLE, DE_PLL_LOCK, DE_PLL_ON};
    use crate::init::{self, FUSE_STATUS};
    use crate::sim::Sim;
    use alloc::boxed::Box;
    use alloc::collections::BTreeMap;

    /// A display engine whose hardware answers: wells, buffer slices, the clock's PLL, the power controller.
    fn engine() -> Sim {
        let mut s = Sim::new();
        s.set(FUSE_STATUS, 0b111 << 25);
        fn wells(regs: &mut BTreeMap<u32, u32>) {
            let at = |r: &BTreeMap<u32, u32>, a| r.get(&a).copied().unwrap_or(0) & 0xaaaa_aaaa;
            let asked = at(regs, PWR_WELL_CTL2) | at(regs, PWR_WELL_FIRMWARE);
            let mine = at(regs, PWR_WELL_CTL2);
            regs.insert(PWR_WELL_CTL2, mine | asked >> 1);
        }
        for reg in [PWR_WELL_CTL2, PWR_WELL_FIRMWARE] {
            s.on_write(reg, Box::new(|regs, _, _| wells(regs)));
        }
        for reg in DBUF_CTL {
            s.on_write(
                reg,
                Box::new(|regs, reg, v| {
                    regs.insert(reg, v & DBUF_POWER_REQUEST | (v & DBUF_POWER_REQUEST) >> 1);
                }),
            );
        }
        s.on_write(
            DE_PLL_ENABLE,
            Box::new(|regs, reg, v| {
                let lock = if v & DE_PLL_ON != 0 { DE_PLL_LOCK } else { 0 };
                regs.insert(reg, v & !DE_PLL_LOCK | lock);
            }),
        );
        s.on_write(
            clocks::PMDEMAND1,
            Box::new(|regs, reg, v| {
                regs.insert(reg, v & !(1 << 31));
            }),
        );
        s
    }

    #[test]
    fn everything_goes_off_in_order_and_a_cold_start_brings_it_back() {
        let mut s = engine();
        // as the firmware leaves it: its own requests for the wells, two buffer slices
        s.write(PWR_WELL_FIRMWARE, Well::Pw1.req() | Well::Pw2.req() | Well::Pipe(0).req());
        init::core_init(&mut s, 148_500, false).unwrap();
        power::dbuf_on(&mut s, 1).unwrap();
        s.writes.clear();
        down(&mut s, 4).unwrap();
        assert_eq!(s.get(PWR_WELL_CTL2), 0, "no well has power, whoever asked for it");
        assert!(DBUF_CTL.iter().all(|r| s.get(*r) == 0));
        assert_eq!(s.get(DE_PLL_ENABLE) & (DE_PLL_ON | DE_PLL_LOCK), 0);
        assert_eq!(s.get(CDCLK_CTL) & 0x7ff, 36, "19.2 MHz past the PLL");
        assert_eq!(s.get(clocks::PMDEMAND1) >> 20 & 0x7ff, 19);
        assert_eq!(s.get(DC_STATE_EN), DC9 | HOLD_PG1_LATCHES);
        // the clock ends after the buffer and before the core's well
        let at = |reg: u32| s.writes.iter().rposition(|w| w.0 == reg).unwrap();
        assert!(at(DBUF_CTL[3]) < at(DE_PLL_ENABLE) && at(DE_PLL_ENABLE) < at(PWR_WELL_CTL2));
        assert!(at(PWR_WELL_CTL2) < at(DC_STATE_EN));
        up(&mut s);
        let done = init::core_init(&mut s, 148_500, false).unwrap();
        assert!(done.pw1 && done.dbuf && done.cdclk == Some(192_000), "{done:?}");
        assert_eq!(s.get(DC_STATE_EN), 0);
        assert!(power::is_on(&mut s, Well::Pw1));
    }

    #[test]
    fn a_running_pipe_keeps_the_core_up() {
        let mut s = engine();
        init::core_init(&mut s, 148_500, false).unwrap();
        s.set(regs::pipe(1, TRANSCONF), TRANSCONF_STATE);
        let n = s.writes.len();
        assert!(down(&mut s, 4).is_err());
        assert_eq!(s.writes.len(), n, "nothing was touched");
    }

    #[test]
    fn a_well_somebody_else_keeps_is_no_error() {
        let mut s = engine();
        init::core_init(&mut s, 148_500, false).unwrap();
        // remote management asks for power well 1 in its own register: the state stays
        s.on_write(PWR_WELL_CTL2, Box::new(|regs, reg, v| {
            regs.insert(reg, v | 1);
        }));
        s.on_write(PWR_WELL_FIRMWARE, Box::new(|_, _, _| {}));
        down(&mut s, 4).unwrap();
        assert_eq!(s.get(DC_STATE_EN) & DC9, DC9);
    }
}
