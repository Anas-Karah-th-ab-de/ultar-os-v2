//! Code 128 (ISO/IEC 15417): every sign is three dark and three light runs, eleven modules wide;
//! the last one but one is a check over all of them. Three sets of signs: capitals and control
//! signs (A), capitals and small letters (B), pairs of digits (C).

use crate::line::{best, off, units};
use crate::search::Read;
use crate::Kind;

/// The widths of the signs 0 to 105 and of the first six runs of the end sign (106).
const SIGNS: [[u8; 6]; 107] = {
    let text = b"212222222122222221121223121322131222122213122312132212221213\
221312231212112232122132122231113222123122123221223211221132221231213212223112312131\
311222321122321221312212322112322211212123212321232121111323131123131321112313132113\
132311211313231113231311112133112331132131113123113321133121313121211331231131213113\
213311213131311123311321331121312113312311332111314111221411431111111224111422121124\
121421141122141221112214112412122114122411142112142211241211221114413111241112134111\
111242121142121241114212124112124211411212421112421211212141214121412121111143111341\
131141114113114311411113411311113141114131311141411131211412211214211232233111";
    let mut signs = [[0; 6]; 107];
    let mut i = 0;
    while i < text.len() {
        signs[i / 6][i % 6] = text[i] - b'0';
        i += 1;
    }
    signs
};
/// The end sign, and its last bar in modules.
const END: usize = 106;
const LAST: f32 = 2.0;
/// The sign that begins a code in set A; B and C follow it.
const START: usize = 103;
/// Modules that must be light beside the code.
const QUIET: f32 = 5.0;
/// Most the ink may have run, in modules.
const INK: f32 = 0.6;
/// Most signs in one code.
const MOST: usize = 96;

fn widths(sign: usize) -> [f32; 6] {
    SIGNS[sign].map(f32::from)
}

/// A code whose first bar is `runs[at]`, when one stands there.
pub(crate) fn read(runs: &[f32], at: usize) -> Option<Read> {
    let sum = |from: usize| Some(runs.get(from..from + 6)?.iter().sum::<f32>());
    let mut wide = sum(at)?;
    if runs.get(at.checked_sub(1)?)? * 11.0 < QUIET * wide {
        return None;
    }
    let (start, ink) = start(&runs[at..at + 6])?;
    let mut signs = vec![start];
    let mut from = at + 6;
    loop {
        let now = sum(from)?;
        if !(0.7..=1.4).contains(&(now / wide)) || signs.len() > MOST {
            return None;
        }
        wide = now;
        let found = units::<6>(&runs[from..from + 6], 11.0, ink, true);
        let sign = best((0..=END).map(|s| off(&found, widths(s))), 1.1, 0.3)?;
        if sign == END {
            break;
        }
        signs.push(sign);
        from += 6;
    }
    let module = wide / 11.0;
    let last = runs.get(from + 6)? / module - ink;
    let beside = runs.get(from + 7).copied().unwrap_or(0.0);
    if (last - LAST).abs() > 0.8 || beside < QUIET * module {
        return None;
    }
    Some(Read {
        kind: Kind::Code128,
        text: text(&signs)?,
        runs: from + 7 - at,
    })
}

/// The sign that begins a code, and how much the ink ran.
fn start(runs: &[f32]) -> Option<(usize, f32)> {
    let dark = |w: [f32; 6]| w[0] + w[2] + w[4];
    let found = units::<6>(runs, 11.0, 0.0, true);
    let one = |sign: usize| {
        let ink = (dark(found) - dark(widths(sign))) / 3.0;
        if ink.abs() > INK {
            return f32::MAX;
        }
        off(&units::<6>(runs, 11.0, ink, true), widths(sign))
    };
    let sign = START + best((START..END).map(one), 0.9, 0.3)?;
    Some((sign, (dark(found) - dark(widths(sign))) / 3.0))
}

/// What the signs say, when the check sign (the last one) fits.
fn text(signs: &[usize]) -> Option<String> {
    let (check, signs) = signs.split_last()?;
    let weighed = signs.iter().enumerate().map(|(i, s)| i.max(1) * s);
    if weighed.sum::<usize>() % 103 != *check || signs.len() < 2 {
        return None;
    }
    let mut set = b"ABC"[signs[0] - START];
    let (mut text, mut once) = (String::new(), None);
    for (i, &sign) in signs.iter().enumerate().skip(1) {
        let now = once.take().unwrap_or(set);
        match (now, sign) {
            (b'C', 0..=99) => {
                text.push(char::from(b'0' + (sign / 10) as u8));
                text.push(char::from(b'0' + (sign % 10) as u8));
            }
            (b'A', 64..=95) => text.push(char::from((sign - 64) as u8)),
            (b'A' | b'B', 0..=95) => text.push(char::from((sign + 32) as u8)),
            // the sign of goods and logistics codes: at the front it says so, later it ends a
            // part of changing length
            (_, 102) if i == 1 => {}
            (_, 102) => text.push('\u{1d}'),
            (b'A' | b'B', 98) => once = Some(if now == b'A' { b'B' } else { b'A' }),
            (b'A' | b'B', 99) => set = b'C',
            (b'A' | b'C', 100) => set = b'B',
            (b'B' | b'C', 101) => set = b'A',
            // letters beyond ASCII, orders to the reader: nothing this can say truly
            _ => return None,
        }
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slips in the table would break one of these: every sign is eleven modules wide, its dark
    /// ones are an even number, and no two are alike.
    #[test]
    fn the_signs_are_sound() {
        for (i, s) in SIGNS.iter().enumerate() {
            assert_eq!(s.iter().map(|n| u32::from(*n)).sum::<u32>(), 11, "{i}");
            assert!(s.iter().all(|n| (1..=4).contains(n)), "{i}");
            let dark = s[0] + s[2] + s[4];
            assert_eq!(dark % 2, 0, "{i}");
            assert_eq!(SIGNS.iter().filter(|o| *o == s).count(), 1, "{i}");
        }
    }

    #[test]
    fn the_sets_change_and_the_check_must_fit() {
        // set B "Ab", then C "1234", back to A with a tab
        let mut signs = vec![104, 33, 66, 99, 12, 34, 101, 73];
        let sum: usize = signs.iter().enumerate().map(|(i, s)| i.max(1) * s).sum();
        signs.push(sum % 103);
        assert_eq!(text(&signs).as_deref(), Some("Ab1234\t"));
        *signs.last_mut().unwrap() ^= 1;
        assert_eq!(text(&signs), None);
        // one letter of the other set
        let mut signs = vec![103, 33, 98, 66, 33];
        let sum: usize = signs.iter().enumerate().map(|(i, s)| i.max(1) * s).sum();
        signs.push(sum % 103);
        assert_eq!(text(&signs).as_deref(), Some("AbA"));
    }
}
