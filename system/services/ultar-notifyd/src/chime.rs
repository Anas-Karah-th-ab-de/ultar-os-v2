//! The sound of a notification: two short soft tones, made here – no file, nobody's recording.

use std::f32::consts::TAU;

/// Samples per second.
pub const RATE: u32 = 48_000;
/// The two tones in Hertz (a fourth) and how long each one lasts, in milliseconds.
const TONES: [(f32, u32); 2] = [(659.3, 90), (880.0, 170)];
/// Loudest value of a sample (1: full): a hint, not an alarm.
const PEAK: f32 = 0.22;
/// How long a tone swells, in seconds.
const ATTACK: f32 = 0.004;
/// At least this long lies between two sounds, in milliseconds: a burst of messages is heard
/// once.
pub const APART_MS: u64 = 3000;

/// The sound (PCM16, mono, [`RATE`]).
pub fn samples() -> Vec<i16> {
    let mut out = Vec::new();
    for (hertz, ms) in TONES {
        let n = RATE * ms / 1000;
        let length = ms as f32 / 1000.0;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            // it swells quickly and dies away to silence at its end
            let fade = (1.0 - t / length).powi(2) * (t / ATTACK).min(1.0);
            let wave = (TAU * hertz * t).sin() + 0.25 * (2.0 * TAU * hertz * t).sin();
            out.push((wave * fade * PEAK * f32::from(i16::MAX)) as i16);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_is_short_soft_and_does_not_click() {
        let s = samples();
        assert_eq!(s.len(), (RATE * 260 / 1000) as usize);
        let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
        assert!((3000..10_000).contains(&peak), "{peak}");
        let jump = |w: &[i16]| (i32::from(w[1]) - i32::from(w[0])).abs();
        assert!(s.windows(2).map(jump).max().unwrap() < 1500);
        assert!(s[0].abs() < 50 && s[s.len() - 1].abs() < 50);
    }
}
