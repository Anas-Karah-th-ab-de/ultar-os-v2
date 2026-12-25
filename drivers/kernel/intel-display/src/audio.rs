//! Sound beside the picture (HDMI, DisplayPort): what the display engine has to be told so that the stream of the
//! sound controller next to it goes out with the picture of a transcoder. The other half – the codec behind the
//! plugs – is `ultar-hda`.
//!
//! * [`power`]: once, before the sound controller looks for its codecs: the clock between the two halves;
//! * [`on`]: with a picture on a sink that takes sound: the codec sees a monitor at the plug ("presence"), the
//!   engine works out the clock values that go with the samples;
//! * [`off`]: before that picture ends.
//!
//! Registers, bits, the table of HDMI values and the order are those of Linux' `intel_audio.c` (6.12, MIT):
//! `hsw_audio_codec_enable`, `_disable`, `hsw_audio_config_update`, `intel_audio_cdclk_change_post`,
//! `i915_audio_component_get_power`. As there, the monitor's data do not go through the engine's buffer; the sound
//! driver gets them from this one directly.

use crate::hw::{genmask, prep, Hw};

/// `HSW_AUD_CFG`: clock values of a transcoder.
pub const fn config(t: u8) -> u32 {
    0x65000 + 0x100 * t as u32
}
/// `HSW_AUD_M_CTS_ENABLE`.
pub const fn cts(t: u8) -> u32 {
    0x65028 + 0x100 * t as u32
}
/// `HSW_AUD_PIN_ELD_CP_VLD`: what the codec sees at each transcoder, four bits each.
pub const PRESENCE: u32 = 0x650c0;
/// `AUD_FREQ_CNTRL` and its value since display 12 (96 MHz bit clock, eight pieces).
const FREQUENCY: u32 = 0x65900;
const FREQUENCY_96M: u32 = 0x8010;
/// `AUD_PIN_BUF_CTL`, enable.
const BUFFER: u32 = 0x48414;
/// `AUD_TS_CDCLK_M` (enable in bit 31) and `_N`: how the display clock relates to the time stamps.
const STAMP_M: u32 = 0x65ea0;
const STAMP_N: u32 = 0x65ea4;
const ON: u32 = 1 << 31;

const N_FOR_DP: u32 = 1 << 29;
const N_GIVEN: u32 = 1 << 28;
const N_UPPER: u32 = genmask(27, 20);
const N_LOWER: u32 = genmask(15, 4);
const PIXEL_CLOCK: u32 = genmask(19, 16);
const M_FOR_DP: u32 = 1 << 21;
const M_GIVEN: u32 = 1 << 20;

const fn monitor(t: u8) -> u32 {
    1 << 2 << (t as u32 * 4)
}
const fn data_valid(t: u8) -> u32 {
    1 << (t as u32 * 4)
}

/// Pixel clocks (kHz) the engine knows the HDMI clock values for, by their number.
const CLOCKS: [u32; 14] = [
    25_175, 25_200, 27_000, 27_027, 54_000, 54_054, 74_176, 74_250, 148_352, 148_500, 296_703, 297_000, 593_407,
    594_000,
];
/// The number for every other clock (25.2 MHz; the value then follows from what the engine measures).
const OTHER: u32 = 1;

/// N for 48 kHz at the clocks where the engine's own value is not the one of the HDMI specification.
const N_48K: [(u32, u32); 4] = [(296_703, 5824), (297_000, 5120), (593_407, 5824), (594_000, 6144)];

/// How the picture goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// HDMI with this pixel clock (kHz).
    Hdmi(u32),
    /// DisplayPort.
    DisplayPort,
}

/// The clock between display engine and sound controller, for the display clock now (kHz). Before the controller
/// comes out of its reset: a codec without this clock does not answer.
pub fn power<H: Hw>(hw: &mut H, ver: u8, cdclk: u32) {
    if ver >= 12 {
        hw.write(FREQUENCY, FREQUENCY_96M);
    }
    if ver >= 10 {
        hw.rmw(BUFFER, 0, ON);
    }
    stamps(hw, ver, cdclk);
}

/// Has to follow every change of the display clock (kHz).
pub fn stamps<H: Hw>(hw: &mut H, ver: u8, cdclk: u32) {
    if ver >= 13 {
        hw.rmw(STAMP_M, ON, 0);
        hw.write(STAMP_N, (u64::from(cdclk) * 60 / 24_000) as u32);
        hw.write(STAMP_M, 60 | ON);
    }
}

/// The picture of transcoder `t` takes sound along. After the transcoder runs; `blank` waits for one vertical blank.
pub fn on<H: Hw>(hw: &mut H, t: u8, out: Out, mut blank: impl FnMut(&mut H)) {
    hw.rmw(PRESENCE, 0, monitor(t));
    blank(hw);
    hw.rmw(PRESENCE, data_valid(t), 0);
    match out {
        Out::DisplayPort => {
            hw.rmw(config(t), PIXEL_CLOCK | N_UPPER | N_LOWER | N_GIVEN, N_FOR_DP);
        }
        Out::Hdmi(clock) => {
            let number = CLOCKS.iter().position(|c| *c == clock).map_or(OTHER, |i| i as u32);
            let given = N_48K.iter().find(|n| n.0 == clock).map(|n| n.1);
            let (clear, set) = match given {
                Some(n) => (N_UPPER | N_LOWER, N_GIVEN | prep(N_UPPER, n >> 12) | prep(N_LOWER, n & 0xfff)),
                None => (0, 0),
            };
            hw.rmw(config(t), N_FOR_DP | N_GIVEN | PIXEL_CLOCK | clear, prep(PIXEL_CLOCK, number) | set);
            // the engine measures the other half
            hw.rmw(cts(t), M_FOR_DP | M_GIVEN, 0);
        }
    }
}

/// Ends the sound of transcoder `t`; before its picture ends (`blank` as for [`on`]).
pub fn off<H: Hw>(hw: &mut H, t: u8, out: Out, mut blank: impl FnMut(&mut H)) {
    let dp = if out == Out::DisplayPort { N_FOR_DP } else { 0 };
    hw.rmw(config(t), N_FOR_DP | N_UPPER | N_LOWER, N_GIVEN | dp);
    hw.rmw(PRESENCE, data_valid(t), 0);
    blank(hw);
    blank(hw);
    hw.rmw(PRESENCE, monitor(t), 0);
}

/// Whether the codec sees a monitor at transcoder `t`.
pub fn is_on<H: Hw>(hw: &mut H, t: u8) -> bool {
    hw.read(PRESENCE) & monitor(t) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;

    #[test]
    fn the_clock_between_the_halves_follows_the_display_clock() {
        let mut hw = Sim::new();
        power(&mut hw, 14, 192_000);
        assert_eq!(hw.get(0x65900), 0x8010);
        assert_eq!(hw.get(0x48414), 1 << 31);
        assert_eq!((hw.get(0x65ea4), hw.get(0x65ea0)), (480, 60 | 1 << 31));
        stamps(&mut hw, 14, 556_800);
        assert_eq!(hw.get(0x65ea4), 1392);
        // off while it changes
        assert_eq!(hw.writes_to(0x65ea0)[1..], [60 | 1 << 31, 60, 60 | 1 << 31]);
        let mut old = Sim::new();
        power(&mut old, 9, 337_500);
        assert_eq!((old.get(0x65900), old.get(0x48414), old.get(0x65ea0)), (0, 0, 0));
    }

    #[test]
    fn a_displayport_picture_takes_sound_along() {
        let mut hw = Sim::new();
        hw.set(PRESENCE, 1 << 4); // left over from the firmware
        hw.set(config(1), 0xfff0 | 7 << 16);
        let mut blanks = 0;
        on(&mut hw, 1, Out::DisplayPort, |_| blanks += 1);
        assert_eq!(blanks, 1);
        assert_eq!(hw.get(PRESENCE), 1 << 6, "a monitor at the second transcoder, no data in the buffer");
        assert_eq!(hw.get(0x65100), 1 << 29);
        assert!(is_on(&mut hw, 1) && !is_on(&mut hw, 0));
        off(&mut hw, 1, Out::DisplayPort, |_| blanks += 1);
        assert_eq!((blanks, hw.get(PRESENCE), hw.get(0x65100)), (3, 0, 3 << 28));
    }

    #[test]
    fn hdmi_gets_the_values_of_its_specification() {
        let run = |clock| {
            let mut hw = Sim::new();
            hw.set(cts(0), 3 << 20 | 0x1234);
            on(&mut hw, 0, Out::Hdmi(clock), |_| {});
            assert_eq!(hw.get(cts(0)), 0x1234);
            hw.get(config(0))
        };
        assert_eq!(run(148_500), 9 << 16, "the engine knows N itself");
        assert_eq!(run(74_250), 7 << 16);
        assert_eq!(run(241_500), 1 << 16, "a computer mode");
        // 5120 = 1 << 12 | 0x400, 6144 = 1 << 12 | 0x800
        assert_eq!(run(297_000), 11 << 16 | 1 << 28 | 1 << 20 | 0x400 << 4);
        assert_eq!(run(594_000), 13 << 16 | 1 << 28 | 1 << 20 | 0x800 << 4);
    }
}
