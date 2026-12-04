//! Pointer acceleration (`pointer.acceleration`, `Request::ConfigurePointer`): faster
//! movements travel farther. The profile measures the velocity of the relative motion
//! between two events; a driver that reports no usable event times is passed through
//! unchanged (as with the key repeat).
//!
//! The curve follows Windows' "enhance pointer precision" at its default speed: slow,
//! careful moves stay exact, ordinary hand moves (1–3 counts per millisecond, about 1–3
//! inches per second with a 1000-cpi mouse) already travel about twice as far, and fast
//! flicks cross the screen (found on server3: with acceleration only above 3 counts/ms the
//! pointer felt slow next to Windows).

/// The curve: velocity (device units per millisecond) → factor, linear in between and
/// flat beyond the last point.
const CURVE: [(f64, f64); 5] = [(0.0, 1.0), (0.4, 1.0), (1.5, 1.7), (5.0, 2.6), (15.0, 3.2)];

/// The factor at `velocity` on [`CURVE`].
fn on_curve(velocity: f64) -> f64 {
    let mut prev = CURVE[0];
    for &(v, f) in &CURVE[1..] {
        if velocity <= v {
            let share = (velocity - prev.0) / (v - prev.0);
            return prev.1 + share.clamp(0.0, 1.0) * (f - prev.1);
        }
        prev = (v, f);
    }
    prev.1
}

/// The acceleration profile and the time of the last motion event.
#[derive(Clone, Debug)]
pub struct Acceleration {
    /// The profile is on (`pointer.acceleration`; the schema's default).
    pub on: bool,
    /// When the last motion event was, in microseconds (0: none yet).
    last_us: u64,
}

impl Default for Acceleration {
    fn default() -> Self {
        Acceleration {
            on: true,
            last_us: 0,
        }
    }
}

impl Acceleration {
    /// The factor a motion of `(dx, dy)` at `time_us` is multiplied by: between 1 (slow)
    /// and the end of [`CURVE`] (fast). Without a previous event time, or with one that does not move
    /// forward, the motion passes as reported – a velocity cannot be measured then.
    pub fn factor(&mut self, dx: f32, dy: f32, time_us: u64) -> f64 {
        let previous = self.last_us;
        if time_us > previous {
            self.last_us = time_us;
        }
        if !self.on || previous == 0 || time_us <= previous {
            return 1.0;
        }
        let dt_ms = (time_us - previous) as f64 / 1000.0;
        // A pause longer than a frame is a new start, not a slow move: measure the motion
        // over at most 20 ms so that the first event after a rest is not taken as slow.
        let velocity = f64::from(dx).hypot(f64::from(dy)) / dt_ms.min(20.0);
        on_curve(velocity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A motion of `dx` units at `ms` milliseconds.
    fn at(accel: &mut Acceleration, dx: f32, ms: u64) -> f64 {
        accel.factor(dx, 0.0, ms * 1000)
    }

    #[test]
    fn slow_motion_passes_and_fast_motion_travels_farther() {
        let mut accel = Acceleration::default();
        assert!(accel.on);
        // The first event has no previous time: as reported.
        assert_eq!(at(&mut accel, 300.0, 10), 1.0);
        // 4 units per 10 ms = 0.4/ms: careful moves stay exact.
        assert_eq!(at(&mut accel, 4.0, 20), 1.0);
        assert_eq!(at(&mut accel, 2.0, 30), 1.0);
        // An ordinary hand move (1.5/ms) travels 1.7 times as far, a quick one (5/ms) 2.6 times.
        assert!((at(&mut accel, 15.0, 40) - 1.7).abs() < 1e-9);
        assert!((at(&mut accel, 50.0, 50) - 2.6).abs() < 1e-9);
        // Beyond 15/ms the factor stays at the end of the curve.
        assert!((at(&mut accel, 300.0, 60) - 3.2).abs() < 1e-9);
        assert!((at(&mut accel, 3000.0, 70) - 3.2).abs() < 1e-9);
        // Direction does not matter, only speed.
        assert!((at(&mut accel, -15.0, 80) - 1.7).abs() < 1e-9);
        // After a rest the first small motion is not mistaken for a fast one.
        assert_eq!(at(&mut accel, 2.0, 2000), 1.0);
    }

    #[test]
    fn the_curve_rises_without_steps() {
        let mut last = 0.0;
        for i in 0..200 {
            let f = on_curve(f64::from(i) * 0.1);
            assert!(f >= last && f <= 3.2);
            last = f;
        }
    }

    #[test]
    fn switched_off_the_motion_passes_as_reported() {
        let mut accel = Acceleration {
            on: false,
            ..Acceleration::default()
        };
        for ms in 1..=4 {
            assert_eq!(at(&mut accel, 300.0, ms * 10), 1.0);
        }
        // Turning it on at runtime measures again at once (the times were kept).
        accel.on = true;
        assert!((at(&mut accel, 300.0, 50) - 3.2).abs() < 1e-9);
        accel.on = false;
        assert_eq!(at(&mut accel, 300.0, 60), 1.0);
    }

    #[test]
    fn events_without_usable_times_pass_as_reported() {
        let mut accel = Acceleration::default();
        // A driver that stamps every event 0 (tests, a kernel without times).
        for _ in 0..4 {
            assert_eq!(accel.factor(300.0, 0.0, 0), 1.0);
        }
        // Times that stand still or go backwards cannot measure a velocity either.
        let mut accel = Acceleration::default();
        assert_eq!(at(&mut accel, 300.0, 10), 1.0);
        assert_eq!(at(&mut accel, 300.0, 10), 1.0, "same time");
        assert_eq!(at(&mut accel, 300.0, 5), 1.0, "backwards");
        assert!(
            (at(&mut accel, 300.0, 20) - 3.2).abs() < 1e-9,
            "forward again"
        );
    }
}
