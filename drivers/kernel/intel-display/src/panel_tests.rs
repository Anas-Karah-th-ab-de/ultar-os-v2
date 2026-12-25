//! The sequencer of a panel as the registers show it: it takes its time for every step, and it says so.

use super::*;
use crate::error::Error;
use crate::sim::Sim;
use alloc::boxed::Box;
use alloc::vec;

const STATUS: u32 = 0xc7200;
const CTL: u32 = 0xc7204;

/// A panel as the firmware leaves it: 200 ms up, 50/40 ms for the light, 100 ms down, 500 ms of rest; the light at 40 %.
fn laptop() -> Sim {
    let mut hw = Sim::new();
    hw.set(0xc7208, 2000 << 16 | 500);
    hw.set(0xc720c, 1000 << 16 | 400);
    hw.set(CTL, 5 << 4 | 0b111);
    hw.set(STATUS, 1 << 31 | 8);
    hw.set(0xc8250, 1 << 31);
    hw.set(0xc8254, 96_000);
    hw.set(0xc8258, 38_400);
    hw.on_write(
        CTL,
        Box::new(|regs, _, v| {
            let status = regs.get(&STATUS).copied().unwrap_or(0);
            let next = match (status >> 31, v & 1) {
                (0, 1) => 1 << 31 | 8,
                // the rest before the next start runs
                (1, 0) => 1 << 27,
                _ => status,
            };
            regs.insert(STATUS, next);
        }),
    );
    hw
}

#[test]
fn the_times_of_the_firmware_are_taken_over_and_empty_ones_are_the_longest() {
    let mut hw = laptop();
    let p = Power::take(&mut hw, 0, 14);
    let mine = Delays {
        up: 200,
        light_on: 50,
        light_off: 40,
        down: 100,
        cycle: 500,
    };
    assert_eq!(p.delays(), mine);
    // the sequencer does not wait for the light a second time, and it still has the power switched on
    assert_eq!((hw.get(0xc7208), hw.get(0xc720c)), (2000 << 16 | 1, 1000 << 16 | 1));
    assert_eq!(hw.get(CTL), 5 << 4 | 0b111);
    assert!(p.is_on(&mut hw));
    // a second start of the driver finds its own ones there: the light's times count as unknown, not as nothing
    assert_eq!(Power::take(&mut hw, 0, 14).delays().light_on, 50);
    let mut empty = Sim::new();
    let p = Power::take(&mut empty, 1, 14);
    assert_eq!(p.delays(), LONGEST);
    assert_eq!(empty.get(0xc7308), 2100 << 16 | 1, "the second sequencer");
}

#[test]
fn the_sequencer_and_the_light_that_run_are_found() {
    let mut hw = Sim::new();
    assert_eq!((Power::find(&mut hw), Light::find(&mut hw)), (0, 0));
    hw.set(0xc7304, 1 << 3);
    assert_eq!(Power::find(&mut hw), 1, "the one that feeds an AUX channel");
    hw.set(0xc7200, 1 << 31);
    hw.set(0xc8350, 1 << 31);
    assert_eq!((Power::find(&mut hw), Light::find(&mut hw)), (0, 1));
}

#[test]
fn power_comes_back_only_after_the_rest_and_the_clock_stays_on_meanwhile() {
    let mut hw = laptop();
    let p = Power::take(&mut hw, 0, 14);
    p.off(&mut hw).unwrap();
    assert_eq!(hw.get(CTL) & 0xf, 0, "supply, reset, AUX supply and light");
    assert!(!p.answers(&mut hw));
    // the rest is over after some looks
    hw.after_reads(STATUS, 40, 0);
    let start = hw.now_us();
    p.on(&mut hw).unwrap();
    assert!(hw.now_us() - start >= 100, "it waited");
    assert_eq!(hw.get(CTL) & 0xf, 0b11);
    assert_eq!(hw.writes_to(0xc2020), vec![1 << 29, 0], "clock gate off around it");
    assert!(p.is_on(&mut hw));
    // on already: nothing is written
    let n = hw.writes.len();
    p.on(&mut hw).unwrap();
    assert_eq!(hw.writes.len(), n);
}

#[test]
fn a_panel_that_never_comes_on_is_an_error_and_leaves_the_clock_gate_as_it_was() {
    let mut hw = Sim::new();
    let p = Power::take(&mut hw, 0, 9);
    assert!(matches!(p.on(&mut hw), Err(Error::Timeout { reg: STATUS, .. })));
    assert!(hw.writes_to(0xc2020).is_empty(), "display 9 has no such workaround");
    let p = Power::take(&mut hw, 0, 14);
    assert!(p.on(&mut hw).is_err());
    assert_eq!(hw.get(0xc2020), 0);
}

#[test]
fn a_panel_that_is_off_answers_with_the_aux_supply_alone() {
    let mut hw = laptop();
    let p = Power::take(&mut hw, 0, 14);
    p.off(&mut hw).unwrap();
    hw.set(STATUS, 0);
    let start = hw.now_us();
    p.aux_on(&mut hw).unwrap();
    assert!(p.answers(&mut hw) && !p.is_on(&mut hw));
    assert!(hw.now_us() - start >= 200_000, "until the panel answers");
    let n = hw.writes.len();
    p.aux_on(&mut hw).unwrap();
    assert_eq!(hw.writes.len(), n, "on already");
    p.on(&mut hw).unwrap();
    assert_eq!(hw.get(CTL) & 0xf, 0b11, "the supply took over");
}

#[test]
fn the_light_waits_for_the_picture_and_goes_first() {
    let mut hw = laptop();
    let p = Power::take(&mut hw, 0, 14);
    let start = hw.now_us();
    p.let_light(&mut hw, false);
    assert_eq!((hw.get(CTL) & 0xf, hw.now_us() - start), (0b011, 40_000));
    p.let_light(&mut hw, true);
    assert_eq!((hw.get(CTL) & 0xf, hw.now_us() - start), (0b111, 90_000));
}

#[test]
fn brightness_goes_from_a_twentieth_to_the_period() {
    let mut hw = laptop();
    let l = Light::take(&mut hw, 0, 38_400);
    assert_eq!(l.value(&mut hw), (38_400, 96_000));
    l.set(&mut hw, 96_001);
    assert_eq!(hw.get(0xc8258), 96_000);
    l.set(&mut hw, 0);
    assert_eq!(hw.get(0xc8258), 4_800, "never dark");
    l.off(&mut hw);
    assert_eq!(hw.get(0xc8250), 0);
    l.on(&mut hw, 48_000);
    assert_eq!((hw.get(0xc8250), hw.get(0xc8254), hw.get(0xc8258)), (1 << 31, 96_000, 48_000));
}

#[test]
fn a_light_nobody_set_up_gets_200_hz_and_one_that_is_bright_when_low_stays_so() {
    let mut hw = Sim::new();
    hw.set(0xc8350, 1 << 29);
    let l = Light::take(&mut hw, 1, 38_400);
    assert_eq!(l.value(&mut hw), (0, 192_000));
    l.on(&mut hw, 192_000);
    assert_eq!(hw.writes_to(0xc8350), vec![1 << 29, 1 << 29, 1 << 31 | 1 << 29]);
    assert_eq!((hw.get(0xc8354), hw.get(0xc8358)), (192_000, 192_000));
}
