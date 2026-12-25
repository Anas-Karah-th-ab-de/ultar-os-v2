//! The ink of a line: which places of it are written on, and the pieces they make.
//!
//! The strips the finding gives are higher than the writing in them, and the model that reads
//! takes a line at one height: whatever is blank above and below it makes the letters smaller,
//! until two thin ones fall into one column of the model and one of them is lost. So a strip is
//! brought close to its ink before it is read ([`close`]).

use crate::picture::{Picture, Strip};
use std::ops::Range;

/// Rows a line is looked at in.
pub const ROWS: usize = 48;
/// A piece with less ink than this (fields) is a speck.
const SPECK: usize = 4;
/// So much of the height of the writing stays blank above it and below it.
const AROUND: f32 = 0.2;

/// The ink of a part of a line.
pub struct Ink {
    pub columns: usize,
    /// Column after column, each from the top.
    on: Vec<bool>,
}

impl Ink {
    /// The ink of `part` (from, to: parts of the line's length) of the line in `strip`.
    pub fn of(picture: &Picture, strip: &Strip, part: (f32, f32)) -> Ink {
        let step = strip.h / ROWS as f32;
        let columns = ((part.1 - part.0) * strip.w / step).ceil().max(1.0) as usize;
        let light = |i: usize| {
            let along = part.0 * strip.w + ((i / ROWS) as f32 + 0.5) * step;
            picture.light(strip.at(along, ((i % ROWS) as f32 + 0.5) * step))
        };
        let all: Vec<f32> = (0..columns * ROWS).map(light).collect();
        let mut sorted = all.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |part: f32| sorted[((sorted.len() - 1) as f32 * part) as usize];
        // most of it is ground: the ink is on the other side
        let (low, ground, high) = (at(0.02), at(0.5), at(0.98));
        let dark = high - ground < ground - low;
        let half = (low + high) / 2.0;
        Ink {
            columns,
            on: all.iter().map(|v| (*v < half) == dark).collect(),
        }
    }

    pub fn column(&self, x: usize) -> &[bool] {
        &self.on[x * ROWS..(x + 1) * ROWS]
    }

    /// The columns of `x` that have ink in the row `y`: the first and the last.
    fn row(&self, x: &Range<usize>, y: usize) -> Option<(usize, usize)> {
        let mut there = x.clone().filter(|x| self.column(*x)[y]);
        let first = there.next()?;
        Some((first, there.next_back().unwrap_or(first)))
    }

    /// The pieces of ink from the left: what blank columns part.
    pub fn pieces(&self) -> Vec<Piece> {
        let inked = |x: &usize| self.column(*x).contains(&true);
        let columns: Vec<bool> = (0..self.columns).map(|x| inked(&x)).collect();
        let pieces = runs(&columns).into_iter().filter_map(|x| {
            let rows: Vec<bool> = (0..ROWS).map(|y| self.row(&x, y).is_some()).collect();
            let parts = runs(&rows);
            let y = parts.first()?.start..parts.last()?.end;
            (x.len() * y.len() >= SPECK).then_some(Piece { x, y, parts })
        });
        pieces.collect()
    }

    /// How far a thin stroke leans to the right at its upper end, in columns; `None`: it is none.
    pub fn lean(&self, p: &Piece, widest: f32) -> Option<f32> {
        let middle = |y: usize| {
            let (a, b) = self.row(&p.x, y)?;
            ((b - a + 1) as f32 <= widest).then_some((a + b) as f32 / 2.0)
        };
        let middles: Vec<f32> = p.y.clone().map(middle).collect::<Option<_>>()?;
        let n = (middles.len() / 4).max(1);
        let mean = |m: &[f32]| m.iter().sum::<f32>() / n as f32;
        Some(mean(&middles[..n]) - mean(&middles[middles.len() - n..]))
    }

    /// The rows the writing takes: those of the most ink and of its dots; what is cut off at the
    /// edge above or below belongs to another line. `None`: nothing is written here.
    fn rows(&self) -> Option<Range<usize>> {
        let count = |y: usize| (0..self.columns).filter(|x| self.column(*x)[y]).count();
        let counts: Vec<usize> = (0..ROWS).map(count).collect();
        let on: Vec<bool> = counts.iter().map(|n| *n > 1).collect();
        let runs = runs(&on);
        let much = |r: &Range<usize>| counts[r.clone()].iter().sum::<usize>();
        let main = runs.iter().max_by_key(|r| much(r))?.clone();
        let own = |r: &&Range<usize>| **r == main || r.start > 0 && r.end < ROWS;
        let own: Vec<&Range<usize>> = runs.iter().filter(own).collect();
        Some(own.first()?.start..own.last()?.end)
    }
}

/// `strip` without most of the blank above and below its writing. At least the part `least` of its
/// height stays, and so much that it is no longer than `longest` times its height (a longer line is
/// squeezed to fit into the model's input).
pub fn close(picture: &Picture, strip: Strip, least: f32, longest: f32) -> Strip {
    let ink = Ink::of(picture, &strip, (0.0, 1.0));
    let Some(rows) = ink.rows() else {
        return strip;
    };
    let around = AROUND * rows.len() as f32;
    let least = (least * strip.h).max(strip.w / longest);
    let row = strip.h / ROWS as f32;
    let (top, ground) = (rows.start as f32 - around, rows.end as f32 + around);
    let (top, ground) = (top.max(0.0) * row, ground.min(ROWS as f32) * row);
    let more = ((least - (ground - top)) / 2.0).max(0.0);
    strip.rows((top - more).max(0.0), (ground + more).min(strip.h))
}

/// Where `on` is on without a break.
fn runs(on: &[bool]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (i, _) in on.iter().enumerate().filter(|(_, on)| **on) {
        match found.last_mut().filter(|r| r.end == i) {
            Some(run) => run.end = i + 1,
            None => found.push(i..i + 1),
        }
    }
    found
}

/// A piece of ink: its columns, its rows, and the rows without a break.
pub struct Piece {
    pub x: Range<usize>,
    pub y: Range<usize>,
    pub parts: Vec<Range<usize>>,
}

impl Piece {
    pub fn middle(&self) -> f32 {
        (self.x.start + self.x.end) as f32 / 2.0
    }
}
