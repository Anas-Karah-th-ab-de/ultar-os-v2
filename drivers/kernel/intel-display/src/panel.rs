//! The built-in panel of a laptop (eDP): a sequencer in the south display engine gives it power and takes it away in a
//! fixed order, and a pulse-width output beside it makes its light.
//!
//! * [`Power`]: the panel's supply, the supply of its AUX channel alone ("VDD"), the line that lets the light through;
//! * [`Light`]: how bright.
//!
//! A panel answers over AUX only with one of the two supplies on, and one that lost its supply must not get it again
//! before the time its maker names. The firmware left both running with the right values: they are taken over from the
//! registers, and only where those are empty the longest times of the eDP specification count.
//!
//! Registers, bits, times and the order are those of Linux' `intel_pps.c` and `intel_backlight.c` (6.12, MIT; there the
//! `cnp` functions, for the south display engines since Cannon Lake – Comet Lake and Meteor Lake have that kind).

use crate::error::Result;
use crate::hw::{field, genmask, prep, Hw};

/// `PP_STATUS` of the first sequencer; the second one follows after [`NEXT`].
const POWER_BASE: u32 = 0xc7200;
const LIGHT_BASE: u32 = 0xc8250;
const NEXT: u32 = 0x100;
/// Sequencers and light outputs a south display engine has at most.
pub const COUNT: u8 = 2;

const CONTROL: u32 = 4;
const ON_DELAYS: u32 = 8;
const OFF_DELAYS: u32 = 0xc;

const IS_ON: u32 = 1 << 31;
const SEQUENCE: u32 = genmask(29, 28);
const CYCLE_RUNS: u32 = 1 << 27;
const STATE: u32 = genmask(3, 0);
const STATE_ON: u32 = 8;

const CYCLE: u32 = genmask(8, 4);
const FORCE_VDD: u32 = 1 << 3;
const LET_LIGHT: u32 = 1 << 2;
const NO_RESET: u32 = 1 << 1;
const SUPPLY: u32 = 1;

/// Both delay registers: the supply's in the upper half, the light's in the lower one, in 100 us.
const DELAY_SUPPLY: u32 = genmask(28, 16);
const DELAY_LIGHT: u32 = genmask(12, 0);

/// `SOUTH_DSPCLK_GATE_D` and its bit that keeps the sequencer's clock on (workaround 22019252566, display 13 and 14).
const GATE: u32 = 0xc2020;
const GATE_OFF: u32 = 1 << 29;

/// Longest the sequencer may take for one step.
const STEP_US: u32 = 5_000_000;

/// Times of a panel in milliseconds (T-numbers of the eDP specification).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delays {
    /// Supply on until the panel answers (T1 + T3).
    pub up: u32,
    /// Picture on until the light (T8).
    pub light_on: u32,
    /// Light off until the picture ends (T9).
    pub light_off: u32,
    /// Picture off until the supply (T10).
    pub down: u32,
    /// Supply off until it may come on again (T11 + T12).
    pub cycle: u32,
}

/// The longest times the specification allows, for a panel nobody said anything about.
const LONGEST: Delays = Delays {
    up: 210,
    light_on: 50,
    light_off: 50,
    down: 500,
    cycle: 610,
};

/// The power sequencer of a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Power {
    base: u32,
    ver: u8,
    delays: Delays,
}

impl Power {
    /// The sequencer whose panel has power now, else the one that feeds an AUX channel, else the first.
    pub fn find<H: Hw>(hw: &mut H) -> u8 {
        let at = |i: u8| POWER_BASE + NEXT * u32::from(i);
        let on = (0..COUNT).find(|i| hw.read(at(*i)) & IS_ON != 0);
        on.or_else(|| (0..COUNT).find(|i| hw.read(at(*i) + CONTROL) & FORCE_VDD != 0)).unwrap_or(0)
    }

    /// Takes sequencer `index` over: its times from the registers. The two light times are waited for by the caller
    /// ([`Power::let_light`]), the sequencer itself keeps the shortest one – else it would wait them a second time.
    pub fn take<H: Hw>(hw: &mut H, index: u8, ver: u8) -> Power {
        let base = POWER_BASE + NEXT * u32::from(index.min(COUNT - 1));
        let (on, off, control) = (hw.read(base + ON_DELAYS), hw.read(base + OFF_DELAYS), hw.read(base + CONTROL));
        let ms = |v: u32, mask: u32, longest: u32| match field(v, mask) {
            0 => longest,
            // (what an earlier start of this driver left there)
            1 if mask == DELAY_LIGHT => longest,
            v => v.div_ceil(10),
        };
        let delays = Delays {
            up: ms(on, DELAY_SUPPLY, LONGEST.up),
            light_on: ms(on, DELAY_LIGHT, LONGEST.light_on),
            light_off: ms(off, DELAY_LIGHT, LONGEST.light_off),
            down: ms(off, DELAY_SUPPLY, LONGEST.down),
            cycle: match field(control, CYCLE) {
                0 => LONGEST.cycle,
                v => v * 100,
            },
        };
        hw.write(base + ON_DELAYS, prep(DELAY_SUPPLY, delays.up * 10) | prep(DELAY_LIGHT, 1));
        hw.write(base + OFF_DELAYS, prep(DELAY_SUPPLY, delays.down * 10) | prep(DELAY_LIGHT, 1));
        hw.rmw(base + CONTROL, CYCLE, prep(CYCLE, delays.cycle.div_ceil(100)));
        Power { base, ver, delays }
    }

    /// The panel's times.
    pub fn delays(&self) -> Delays {
        self.delays
    }

    /// The panel has its supply.
    pub fn is_on<H: Hw>(&self, hw: &mut H) -> bool {
        hw.read(self.base) & IS_ON != 0
    }

    /// The panel answers over AUX: one of its supplies is on.
    pub fn answers<H: Hw>(&self, hw: &mut H) -> bool {
        self.is_on(hw) || hw.read(self.base + CONTROL) & FORCE_VDD != 0
    }

    /// Waits until the supply may come on again after it went off.
    fn rested<H: Hw>(&self, hw: &mut H) -> Result<()> {
        hw.wait(self.base, IS_ON | SEQUENCE | CYCLE_RUNS | STATE, 0, STEP_US).map(|_| ())
    }

    /// The supply of the AUX channel alone, to ask a panel that is off who it is; [`Power::on`] and [`Power::off`] end it.
    pub fn aux_on<H: Hw>(&self, hw: &mut H) -> Result<()> {
        if self.answers(hw) {
            return Ok(());
        }
        self.rested(hw)?;
        hw.rmw(self.base + CONTROL, 0, FORCE_VDD);
        hw.delay_us(self.delays.up * 1000);
        Ok(())
    }

    /// Gives the panel its supply and waits until it is ready; before its link is trained.
    pub fn on<H: Hw>(&self, hw: &mut H) -> Result<()> {
        if self.is_on(hw) {
            return Ok(());
        }
        self.rested(hw)?;
        let gate = matches!(self.ver, 13 | 14);
        if gate {
            hw.rmw(GATE, 0, GATE_OFF);
        }
        hw.rmw(self.base + CONTROL, 0, SUPPLY | NO_RESET);
        let on = hw.wait(self.base, IS_ON | SEQUENCE | STATE, IS_ON | STATE_ON, STEP_US);
        if gate {
            hw.rmw(GATE, GATE_OFF, 0);
        }
        hw.rmw(self.base + CONTROL, FORCE_VDD, 0);
        on.map(|_| ())
    }

    /// Takes the supply away, with the one of the AUX channel and the light; after the picture ended.
    pub fn off<H: Hw>(&self, hw: &mut H) -> Result<()> {
        hw.rmw(self.base + CONTROL, SUPPLY | NO_RESET | FORCE_VDD | LET_LIGHT, 0);
        hw.wait(self.base, IS_ON | SEQUENCE, 0, STEP_US).map(|_| ())
    }

    /// Lets the light through (after the picture is there) or not (before it ends), with the panel's wait.
    pub fn let_light<H: Hw>(&self, hw: &mut H, on: bool) {
        if on {
            hw.delay_us(self.delays.light_on * 1000);
            hw.rmw(self.base + CONTROL, 0, LET_LIGHT);
        } else {
            hw.rmw(self.base + CONTROL, LET_LIGHT, 0);
            hw.delay_us(self.delays.light_off * 1000);
        }
    }
}

const LIGHT_ON: u32 = 1 << 31;
/// The panel is bright while the output is low.
const LOW_IS_BRIGHT: u32 = 1 << 29;
const PERIOD: u32 = 4;
const BRIGHT_PART: u32 = 8;
/// The darkest setting: a twentieth. A panel driven below its own least value flickers or goes out, and a person who set
/// it dark by mistake must still see the screen.
const DARKEST: u32 = 20;
/// How often the light is switched when the firmware named no period.
const HZ: u32 = 200;

/// The pulse-width output that makes the light of a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    base: u32,
    /// Clock ticks of one period: the brightest value.
    most: u32,
    low_is_bright: bool,
}

impl Light {
    /// The output that runs now, else the first.
    pub fn find<H: Hw>(hw: &mut H) -> u8 {
        (0..COUNT).find(|i| hw.read(LIGHT_BASE + NEXT * u32::from(*i)) & LIGHT_ON != 0).unwrap_or(0)
    }

    /// Takes output `index` over as the firmware set it up; `raw_khz`: the clock it counts.
    pub fn take<H: Hw>(hw: &mut H, index: u8, raw_khz: u32) -> Light {
        let base = LIGHT_BASE + NEXT * u32::from(index.min(COUNT - 1));
        let most = match hw.read(base + PERIOD) {
            0 => raw_khz * 1000 / HZ,
            n => n,
        };
        Light {
            base,
            most: most.max(DARKEST),
            low_is_bright: hw.read(base) & LOW_IS_BRIGHT != 0,
        }
    }

    /// `(now, most)`: the brightness as the panel has it.
    pub fn value<H: Hw>(&self, hw: &mut H) -> (u32, u32) {
        (hw.read(self.base + BRIGHT_PART).min(self.most), self.most)
    }

    /// The darkest value [`Light::set`] gives.
    pub fn least(&self) -> u32 {
        self.most.div_ceil(DARKEST)
    }

    /// Sets the brightness: `value` of [`Light::value`]'s `most`.
    pub fn set<H: Hw>(&self, hw: &mut H, value: u32) {
        hw.write(self.base + BRIGHT_PART, value.clamp(self.least(), self.most));
    }

    /// Starts the output at `value`; the panel sees it once its sequencer lets it through.
    pub fn on<H: Hw>(&self, hw: &mut H, value: u32) {
        hw.rmw(self.base, LIGHT_ON, 0);
        hw.write(self.base + PERIOD, self.most);
        self.set(hw, value);
        let kind = if self.low_is_bright { LOW_IS_BRIGHT } else { 0 };
        hw.write(self.base, kind);
        hw.write(self.base, kind | LIGHT_ON);
    }

    /// Stops the output.
    pub fn off<H: Hw>(&self, hw: &mut H) {
        hw.rmw(self.base, LIGHT_ON, 0);
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
