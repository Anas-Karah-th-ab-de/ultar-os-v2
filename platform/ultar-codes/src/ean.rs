//! EAN-13, EAN-8 and UPC-A (ISO/IEC 15420): every digit is two light and two dark runs, seven
//! modules wide; three narrow runs stand at both ends and five in the middle. In an EAN-13 the
//! first digit is not drawn: it follows from how the next six are.

use crate::line::{best, off, units};
use crate::search::Read;
use crate::Kind;

/// The widths of the digits 0 to 9 (left half: light, dark, light, dark; right half: the same
/// widths, beginning dark; the other parity of the left half is the same from its end).
const DIGITS: [[f32; 4]; 10] = [
    [3.0, 2.0, 1.0, 1.0],
    [2.0, 2.0, 2.0, 1.0],
    [2.0, 1.0, 2.0, 2.0],
    [1.0, 4.0, 1.0, 1.0],
    [1.0, 1.0, 3.0, 2.0],
    [1.0, 2.0, 3.0, 1.0],
    [1.0, 1.0, 1.0, 4.0],
    [1.0, 3.0, 1.0, 2.0],
    [1.0, 2.0, 1.0, 3.0],
    [3.0, 1.0, 1.0, 2.0],
];
/// Which of the six digits on the left have the other parity, for each first digit (the first of
/// the six is the highest bit).
const FIRST: [u8; 10] = [
    0b00_0000, 0b00_1011, 0b00_1101, 0b00_1110, 0b01_0011, 0b01_1001, 0b01_1100, 0b01_0101,
    0b01_0110, 0b01_1010,
];
/// Modules that must be light beside the code (less than the standard asks for: labels are cut).
const QUIET: f32 = 3.5;
/// Most the ink may have run, in modules.
const INK: f32 = 0.6;
/// How far a guard bar may be from one module.
const GUARD: std::ops::RangeInclusive<f32> = 0.4..=1.7;

/// A code whose first bar is `runs[at]`, when one stands there.
pub(crate) fn read(runs: &[f32], at: usize) -> Option<Read> {
    code(runs, at, 6).or_else(|| code(runs, at, 4))
}

/// The digits of a code with `half` of them on each side.
fn code(runs: &[f32], at: usize, half: usize) -> Option<Read> {
    let (middle, second) = (3 + 4 * half, 8 + 4 * half);
    let end = second + 4 * half;
    let bars = runs.get(at..at + end + 3)?;
    let module = bars.iter().sum::<f32>() / (11 + 14 * half) as f32;
    let beside = |i: usize| runs.get(i).copied().unwrap_or(0.0);
    if beside(at.checked_sub(1)?) < QUIET * module || beside(at + end + 3) < QUIET * module {
        return None;
    }
    let ink = guards(bars, middle, end, module)?;
    let mut digits = Vec::with_capacity(13);
    let mut other = 0u8;
    for i in 0..half {
        let from = 3 + 4 * i;
        let (digit, turned) = digit(&bars[from..from + 4], module, ink, false)?;
        if turned && half == 4 {
            return None;
        }
        digits.push(digit);
        other = other << 1 | u8::from(turned);
    }
    for i in 0..half {
        let from = second + 4 * i;
        let (digit, turned) = digit(&bars[from..from + 4], module, ink, true)?;
        if turned {
            return None;
        }
        digits.push(digit);
    }
    if half == 6 {
        let first = FIRST.iter().position(|f| *f == other)?;
        digits.insert(0, first as u8);
    }
    if !fits(&digits) {
        return None;
    }
    let (kind, digits) = match (half, digits.first()) {
        (4, _) => (Kind::Ean8, digits.as_slice()),
        (_, Some(0)) => (Kind::UpcA, &digits[1..]),
        _ => (Kind::Ean13, digits.as_slice()),
    };
    Some(Read {
        kind,
        text: digits.iter().map(|d| char::from(b'0' + d)).collect(),
        runs: end + 3,
    })
}

/// How much the ink ran, in modules, read from the eleven narrow runs at the ends and in the
/// middle; `None` when they are not all about one module wide.
fn guards(bars: &[f32], middle: usize, end: usize, module: f32) -> Option<f32> {
    let dark = [0, 2, middle + 1, middle + 3, end, end + 2];
    let light = [1, middle, middle + 2, middle + 4, end + 1];
    let mean = |at: &[usize]| at.iter().map(|i| bars[*i]).sum::<f32>() / at.len() as f32 / module;
    let ink = (mean(&dark) - mean(&light)) / 2.0;
    let narrow = |i: usize, ink: f32| GUARD.contains(&(bars[i] / module + ink));
    let all = dark.iter().all(|i| narrow(*i, -ink)) && light.iter().all(|i| narrow(*i, ink));
    (ink.abs() <= INK && all).then_some(ink)
}

/// The digit in four runs and whether it has the other parity.
fn digit(runs: &[f32], module: f32, ink: f32, dark: bool) -> Option<(u8, bool)> {
    let wide = runs.iter().sum::<f32>() / 7.0 / module;
    if !(0.7..=1.4).contains(&wide) {
        return None;
    }
    let widths = units::<4>(runs, 7.0, ink, dark);
    let turned = |d: &[f32; 4]| [d[3], d[2], d[1], d[0]];
    let all = DIGITS.iter().copied().chain(DIGITS.iter().map(turned));
    let found = best(all.map(|d| off(&widths, d)), 0.75, 0.3)?;
    Some(((found % 10) as u8, found >= 10))
}

/// Whether the last digit is the check digit of the others.
fn fits(digits: &[u8]) -> bool {
    let weighed = digits.iter().rev().enumerate();
    let sum: u32 = weighed.map(|(i, d)| u32::from(*d) * [1, 3][i % 2]).sum();
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digits_are_seven_modules_wide_and_all_differ() {
        for (i, d) in DIGITS.iter().enumerate() {
            assert_eq!(d.iter().sum::<f32>(), 7.0, "{i}");
            // the parity: an odd number of dark modules on the left
            assert_eq!((d[1] + d[3]) as u32 % 2, 1, "{i}");
            assert_eq!(DIGITS.iter().filter(|o| *o == d).count(), 1, "{i}");
        }
        for (i, f) in FIRST.iter().enumerate() {
            assert_eq!(f.count_ones(), if i == 0 { 0 } else { 3 }, "{i}");
            assert_eq!(FIRST.iter().filter(|o| *o == f).count(), 1, "{i}");
        }
    }

    #[test]
    fn a_wrong_digit_does_not_fit() {
        assert!(fits(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3, 1]));
        assert!(!fits(&[4, 0, 0, 6, 3, 8, 1, 3, 3, 3, 9, 3, 2]));
        assert!(!fits(&[4, 0, 0, 6, 3, 8, 7, 3, 3, 3, 9, 3, 1]));
        assert!(fits(&[7, 3, 5, 1, 3, 5, 3, 7]));
    }
}
