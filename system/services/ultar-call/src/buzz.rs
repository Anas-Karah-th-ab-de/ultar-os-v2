//! Vibration of a ringing call: one pulse of [`PULSE_MS`] every [`CYCLE`] while the call
//! rings, through the power service (`power.vibrate`). Each pulse ends by itself in the
//! kernel, so a call service that stops or hangs never leaves the motor running; stopping
//! sends `0` only to cut the pulse that is on.
//!
//! The motor is reached through a function given to each step (`power.vibrate` on the bus,
//! a recorder in tests): it answers whether the device has a motor, `None` when the power
//! service did not answer.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::time::{Duration, Instant};

/// Length of one pulse.
pub const PULSE_MS: u32 = 1_000;
/// From the start of one pulse to the start of the next (one second on, 1.5 s off).
pub const CYCLE: Duration = Duration::from_millis(2_500);
/// The short pulse when the person turns vibration on (so they feel what they chose).
pub const FEEDBACK_MS: u32 = 300;

/// The motor: vibrate `ms` (`0`: stop and ask); `Some(present)` when the power service
/// answered.
pub type Motor<'a> = &'a mut dyn FnMut(u32) -> Option<bool>;

/// Vibrates while a call rings.
#[derive(Debug, Default)]
pub struct Buzzer {
    /// Whether the device has a motor, once the power service said so.
    present: Option<bool>,
    /// When the next pulse is due (`None`: not vibrating).
    next: Option<Instant>,
}

impl Buzzer {
    /// True while a ringing call vibrates.
    pub fn buzzing(&self) -> bool {
        self.next.is_some()
    }

    /// Whether the device has a motor; asks the power service until it answers once.
    pub fn present(&mut self, motor: Motor<'_>) -> bool {
        if self.present.is_none() {
            self.present = motor(0);
        }
        self.present == Some(true)
    }

    /// Starts vibrating at `now` (the first pulse comes with the next [`Buzzer::pump`]).
    pub fn start(&mut self, now: Instant) {
        self.next = Some(now);
    }

    /// Stops vibrating and cuts the pulse that is on.
    pub fn stop(&mut self, motor: Motor<'_>) {
        if self.next.take().is_some() && self.present != Some(false) {
            motor(0);
        }
    }

    /// One short pulse (vibration was just turned on), when the device has a motor.
    pub fn feedback(&mut self, motor: Motor<'_>) {
        if self.next.is_none() && self.present(motor) {
            motor(FEEDBACK_MS);
        }
    }

    /// Sends the pulse that is due. A device without a motor ends the vibration at once;
    /// a late step skips the pulses it missed.
    pub fn pump(&mut self, now: Instant, motor: Motor<'_>) {
        let Some(due) = self.next else {
            return;
        };
        if now < due {
            return;
        }
        if self.present == Some(false) {
            self.next = None;
            return;
        }
        match motor(PULSE_MS) {
            Some(false) => {
                self.present = Some(false);
                self.next = None;
                return;
            }
            Some(true) => self.present = Some(true),
            None => {}
        }
        let mut next = due + CYCLE;
        while next <= now {
            next += CYCLE;
        }
        self.next = Some(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A motor that records what it was told and answers `present`.
    fn recorder(present: Option<bool>) -> (Vec<u32>, impl FnMut(&mut Vec<u32>, u32) -> Option<bool>) {
        (Vec::new(), move |seen: &mut Vec<u32>, ms| {
            seen.push(ms);
            present
        })
    }

    #[test]
    fn pulses_every_cycle_while_ringing_and_cuts_the_last_one() {
        let (mut seen, mut answer) = recorder(Some(true));
        let mut motor = |ms| answer(&mut seen, ms);
        let mut b = Buzzer::default();
        let t = Instant::now();
        b.start(t);
        b.pump(t, &mut motor);
        b.pump(t + Duration::from_millis(1_000), &mut motor);
        b.pump(t + CYCLE, &mut motor);
        assert!(b.buzzing());
        b.stop(&mut motor);
        assert!(!b.buzzing());
        b.pump(t + CYCLE * 2, &mut motor);
        drop(motor);
        assert_eq!(seen, vec![PULSE_MS, PULSE_MS, 0]);
    }

    #[test]
    fn a_late_step_skips_the_missed_pulses() {
        let (mut seen, mut answer) = recorder(Some(true));
        let mut motor = |ms| answer(&mut seen, ms);
        let mut b = Buzzer::default();
        let t = Instant::now();
        b.start(t);
        b.pump(t, &mut motor);
        b.pump(t + CYCLE * 5, &mut motor);
        b.pump(t + CYCLE * 5 + Duration::from_millis(10), &mut motor);
        drop(motor);
        assert_eq!(seen, vec![PULSE_MS, PULSE_MS]);
    }

    #[test]
    fn without_a_motor_nothing_more_is_sent() {
        let (mut seen, mut answer) = recorder(Some(false));
        let mut motor = |ms| answer(&mut seen, ms);
        let mut b = Buzzer::default();
        assert!(!b.present(&mut motor));
        let t = Instant::now();
        b.start(t);
        b.pump(t, &mut motor);
        assert!(!b.buzzing());
        b.feedback(&mut motor);
        b.stop(&mut motor);
        drop(motor);
        assert_eq!(seen, vec![0], "only the question");
    }

    #[test]
    fn an_absent_power_service_is_asked_again() {
        let (mut seen, mut answer) = recorder(None);
        let mut motor = |ms| answer(&mut seen, ms);
        let mut b = Buzzer::default();
        assert!(!b.present(&mut motor));
        assert!(!b.present(&mut motor));
        drop(motor);
        assert_eq!(seen, vec![0, 0]);
    }

    #[test]
    fn feedback_is_one_short_pulse() {
        let (mut seen, mut answer) = recorder(Some(true));
        let mut motor = |ms| answer(&mut seen, ms);
        let mut b = Buzzer::default();
        b.feedback(&mut motor);
        drop(motor);
        assert_eq!(seen, vec![0, FEEDBACK_MS]);
    }
}
