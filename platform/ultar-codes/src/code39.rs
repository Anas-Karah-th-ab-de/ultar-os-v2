//! Code 39 (ISO/IEC 16388): every sign is five dark and four light runs, three of them wide; a
//! star stands at both ends. It has no check digit, so its lines are believed later than others
//! (`search`).

use crate::search::Read;
use crate::Kind;

/// The signs in their order.
const SIGNS: &[u8; 44] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. *$/+%";
/// Which of the nine runs of each sign are wide (the first run is the highest bit).
const WIDE: [u16; 44] = [
    0x034, 0x121, 0x061, 0x160, 0x031, 0x130, 0x070, 0x025, 0x124, 0x064, 0x109, 0x049, 0x148,
    0x019, 0x118, 0x058, 0x00d, 0x10c, 0x04c, 0x01c, 0x103, 0x043, 0x142, 0x013, 0x112, 0x052,
    0x007, 0x106, 0x046, 0x016, 0x181, 0x0c1, 0x1c0, 0x091, 0x190, 0x0d0, 0x085, 0x184, 0x0c4,
    0x094, 0x0a8, 0x0a2, 0x08a, 0x02a,
];
/// The sign at both ends.
const STAR: u16 = 0x094;
/// Runs of a sign, and of a sign with the gap behind it.
const RUNS: usize = 9;
/// How much wider a wide run is than a narrow one.
const WIDER: std::ops::RangeInclusive<f32> = 1.6..=4.2;
/// Least and most signs between the stars.
const SIGNS_IN: std::ops::RangeInclusive<usize> = 2..=64;

/// Where narrow ends and wide begins, for dark and for light runs, and the width of a whole
/// sign and of a narrow run.
struct Sizes {
    dark: f32,
    light: f32,
    sign: f32,
    narrow: f32,
}

/// A code whose first bar is `runs[at]`, when one stands there.
pub(crate) fn read(runs: &[f32], at: usize) -> Option<Read> {
    let sizes = sizes(runs.get(at..at + RUNS)?)?;
    let quiet = sizes.sign / 3.0;
    if *runs.get(at.checked_sub(1)?)? < quiet {
        return None;
    }
    let mut text = String::new();
    let mut from = at + RUNS;
    loop {
        // the gap between two signs is light and narrow
        if *runs.get(from)? > sizes.narrow * 3.5 {
            return None;
        }
        let sign = sign(runs.get(from + 1..from + 1 + RUNS)?, &sizes)?;
        from += 1 + RUNS;
        if WIDE[sign] == STAR {
            break;
        }
        text.push(char::from(SIGNS[sign]));
        if text.len() > *SIGNS_IN.end() {
            return None;
        }
    }
    let beside = runs.get(from).copied().unwrap_or(0.0);
    (beside >= quiet && SIGNS_IN.contains(&text.len())).then_some(Read {
        kind: Kind::Code39,
        text,
        runs: from - at,
    })
}

/// The sizes of a code that begins with a star in `runs`.
fn sizes(runs: &[f32]) -> Option<Sizes> {
    let mean = |wide: bool, dark: usize| {
        let of = |i: &usize| (STAR >> (RUNS - 1 - i) & 1 == 1) == wide;
        let at: Vec<usize> = (dark..RUNS).step_by(2).filter(of).collect();
        at.iter().map(|i| runs[*i]).sum::<f32>() / at.len() as f32
    };
    let (dark, dark_wide) = (mean(false, 0), mean(true, 0));
    let (light, light_wide) = (mean(false, 1), mean(true, 1));
    let narrow = (dark + light) / 2.0;
    // ink makes the dark ones wider by as much as the light ones narrower
    let wide = (dark_wide + light_wide) / 2.0 / narrow.max(f32::MIN_POSITIVE);
    let sizes = Sizes {
        dark: (dark + dark_wide) / 2.0,
        light: (light + light_wide) / 2.0,
        sign: runs.iter().sum(),
        narrow,
    };
    let star = WIDER.contains(&wide) && dark_wide > dark * 1.3 && light_wide > light * 1.3;
    (star && WIDE[sign(runs, &sizes)?] == STAR).then_some(sizes)
}

/// The place in [`SIGNS`] and [`WIDE`] of the sign in nine runs.
fn sign(runs: &[f32], sizes: &Sizes) -> Option<usize> {
    let scale = runs.iter().sum::<f32>() / sizes.sign;
    if !(0.7..=1.4).contains(&scale) {
        return None;
    }
    let border = |i: usize| {
        if i.is_multiple_of(2) {
            sizes.dark
        } else {
            sizes.light
        }
    };
    let wide = runs.iter().enumerate().fold(0u16, |bits, (i, run)| {
        bits << 1 | u16::from(*run > border(i) * scale)
    });
    WIDE.iter().position(|w| *w == wide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_has_three_wide_runs_and_none_twice() {
        for (said, wide) in SIGNS.iter().zip(WIDE) {
            assert_eq!(wide.count_ones(), 3, "{said}");
            assert_eq!(WIDE.iter().filter(|w| **w == wide).count(), 1, "{said}");
            assert_eq!(SIGNS.iter().filter(|s| *s == said).count(), 1, "{said}");
        }
    }
}
