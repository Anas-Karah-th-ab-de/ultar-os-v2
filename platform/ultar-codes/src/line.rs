//! One line across the picture as the widths of light and dark in turn. The border between them
//! is the middle of the lightest and the darkest pixel around each place, so a shadow over half
//! of the code does no harm, and it is found between the pixels: a bar may be one and a half of
//! them wide.

use std::collections::VecDeque;

/// Least distance from the border that counts as light or dark (grey levels): paper is not even.
const NOISE: f32 = 6.0;
/// The same as a share of the distance between the lightest and the darkest pixel around.
const CLEAR: f32 = 0.08;

/// The edges of a line: where each run begins, light and dark in turn, light first (empty when
/// the line begins dark), and where the last one ends.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) edges: Vec<f32>,
}

/// How the pixels of a line are looked at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look {
    /// Pixels around a place that say where the border is.
    pub(crate) around: usize,
    /// Brings out narrow bars that ran together (a picture out of focus).
    pub(crate) sharp: bool,
}

impl Line {
    /// The edges in `pixels`.
    pub(crate) fn of(pixels: &[f32], look: Look) -> Line {
        let sharpened: Vec<f32>;
        let pixels = if look.sharp {
            sharpened = sharpen(pixels);
            &sharpened
        } else {
            pixels
        };
        let half = (look.around / 2).max(1);
        let (light, deep) = (most(pixels, half, 1.0), most(pixels, half, -1.0));
        let mut edges = vec![0.0];
        let (mut dark, mut crossed, mut last) = (false, None, 0.0);
        for (i, &value) in pixels.iter().enumerate() {
            let away = value - (light[i] + deep[i]) / 2.0;
            if (away < 0.0) == dark {
                // it went back before it was clear: no edge
                crossed = None;
            } else {
                let at = *crossed.get_or_insert_with(|| crossing(i, last, away));
                if away.abs() > NOISE.max((light[i] - deep[i]) * CLEAR) {
                    edges.push(at);
                    dark = !dark;
                    crossed = None;
                }
            }
            last = away;
        }
        edges.push(pixels.len() as f32);
        Line { edges }
    }

    /// The widths of the runs, light first.
    pub(crate) fn runs(&self) -> Vec<f32> {
        self.edges.windows(2).map(|e| e[1] - e[0]).collect()
    }

    /// The same line read from its other end; `length`: how long it is.
    pub(crate) fn turned(&self, length: f32) -> Line {
        let mut edges: Vec<f32> = self.edges.iter().rev().map(|e| length - e).collect();
        if self.edges.len() % 2 == 1 {
            // it ended dark: an empty light run comes first
            edges.insert(0, 0.0);
        }
        Line { edges }
    }
}

/// Where the value crossed the border, between pixel `i - 1` (`before` away) and `i` (`away`).
fn crossing(i: usize, before: f32, away: f32) -> f32 {
    let whole = before - away;
    if i == 0 || whole.abs() < f32::EPSILON {
        return i as f32;
    }
    i as f32 - 0.5 + (before / whole).clamp(0.0, 1.0)
}

/// The largest pixel up to `half` away from each (`sign` 1), or the smallest (`sign` -1).
fn most(pixels: &[f32], half: usize, sign: f32) -> Vec<f32> {
    // places in the reach whose value nothing behind them beats, the best one in front
    let mut reach: VecDeque<usize> = VecDeque::new();
    let mut next = 0;
    let of = |i: usize| pixels[i] * sign;
    let one = |i: usize| {
        while next < pixels.len() && next <= i + half {
            while reach.back().is_some_and(|b| of(*b) <= of(next)) {
                reach.pop_back();
            }
            reach.push_back(next);
            next += 1;
        }
        while reach.front().is_some_and(|f| f + half < i) {
            reach.pop_front();
        }
        reach.front().map_or(pixels[i], |f| pixels[*f])
    };
    (0..pixels.len()).map(one).collect()
}

fn sharpen(pixels: &[f32]) -> Vec<f32> {
    let at = |i: usize| pixels[i.min(pixels.len() - 1)];
    let one = |(i, p): (usize, &f32)| 2.0 * p - (at(i.saturating_sub(1)) + at(i + 1)) / 2.0;
    pixels.iter().enumerate().map(one).collect()
}

/// The widths `runs` in units of their sum divided by `units`, light ones wider and dark ones
/// narrower by `ink` (ink runs, a bright picture eats bars); `dark`: the first one is dark.
pub(crate) fn units<const N: usize>(runs: &[f32], units: f32, ink: f32, dark: bool) -> [f32; N] {
    let sum: f32 = runs.iter().take(N).sum();
    let mut out = [0.0; N];
    for (i, (to, run)) in out.iter_mut().zip(runs).enumerate() {
        let sign = if i.is_multiple_of(2) == dark {
            -1.0
        } else {
            1.0
        };
        *to = run * units / sum.max(f32::MIN_POSITIVE) + sign * ink;
    }
    out
}

/// How far `widths` are from `pattern` (the sum of the squares).
pub(crate) fn off<const N: usize>(widths: &[f32; N], pattern: [f32; N]) -> f32 {
    let one = |(w, p): (&f32, f32)| (w - p) * (w - p);
    widths.iter().zip(pattern).map(one).sum()
}

/// The place in `all` of what fits best, when it fits well (`most`) and nothing else nearly as
/// well (`lead`).
pub(crate) fn best(all: impl Iterator<Item = f32>, most: f32, lead: f32) -> Option<usize> {
    let (mut first, mut second) = ((usize::MAX, f32::MAX), f32::MAX);
    for (i, off) in all.enumerate() {
        if off < first.1 {
            second = first.1;
            first = (i, off);
        } else if off < second {
            second = off;
        }
    }
    (first.1 <= most && second - first.1 >= lead).then_some(first.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        around: 40,
        sharp: false,
    };

    fn bars(widths: &[usize]) -> Vec<f32> {
        let run =
            |(i, n): (usize, &usize)| vec![if i.is_multiple_of(2) { 220.0 } else { 40.0 }; *n];
        widths.iter().enumerate().flat_map(run).collect()
    }

    fn rounded(line: &Line) -> Vec<usize> {
        let runs = line.runs();
        runs.iter().map(|r| r.round() as usize).collect()
    }

    #[test]
    fn the_widths_come_back_and_from_the_other_end_as_well() {
        let widths = [20, 3, 2, 5, 3, 2, 21];
        let line = Line::of(&bars(&widths), LOOK);
        assert_eq!(rounded(&line), widths);
        let mut turned = widths;
        turned.reverse();
        assert_eq!(rounded(&line.turned(56.0)), turned);
        // a line that ends dark: from the other end it begins dark, after an empty light run
        let line = Line::of(&bars(&[20, 3, 2, 5]), LOOK);
        assert_eq!(rounded(&line.turned(30.0)), [0, 5, 2, 3, 20]);
    }

    #[test]
    fn uneven_paper_has_no_bars_and_a_shadow_does_not_hide_them() {
        let paper: Vec<f32> = (0..300).map(|i| 200.0 + (i * 7 % 5) as f32).collect();
        assert_eq!(Line::of(&paper, LOOK).edges, [0.0, 300.0]);
        let mut half = bars(&[20, 4, 4, 4, 4, 4, 4, 4, 20]);
        for p in half.iter_mut().skip(34) {
            *p *= 0.65;
        }
        assert_eq!(Line::of(&half, LOOK).runs().len(), 9);
    }

    #[test]
    fn the_best_needs_a_lead() {
        assert_eq!(best([3.0, 0.1, 2.0].into_iter(), 0.5, 0.3), Some(1));
        assert_eq!(best([3.0, 0.1, 0.2].into_iter(), 0.5, 0.3), None);
        assert_eq!(best([3.0, 0.9].into_iter(), 0.5, 0.3), None);
        assert_eq!(best(std::iter::empty(), 0.5, 0.3), None);
    }
}
