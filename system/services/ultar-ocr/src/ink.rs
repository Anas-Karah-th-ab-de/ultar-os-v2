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
/// A digit is about so wide (parts of its height) ...
const WIDTH: f32 = 0.8;
/// ... and what is wider than this is more than one, if it is no dash:
const WIDE: f32 = 1.25;
/// that is lower than this part of the line.
const LOW: f32 = 0.17;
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

    fn column(&self, x: usize) -> &[bool] {
        &self.on[x * ROWS..(x + 1) * ROWS]
    }

    /// The places that hang together with `start`, as numbers in `on`; they are marked as `seen`.
    fn around(&self, start: usize, seen: &mut [bool]) -> Vec<usize> {
        let mut own = vec![start];
        seen[start] = true;
        let mut next = 0;
        while let Some(place) = own.get(next).copied() {
            next += 1;
            let (x, y) = (place / ROWS, place % ROWS);
            let columns = x.saturating_sub(1)..(x + 2).min(self.columns);
            let rows = y.saturating_sub(1)..(y + 2).min(ROWS);
            for near in columns.flat_map(|x| rows.clone().map(move |y| x * ROWS + y)) {
                if self.on[near] && !seen[near] {
                    seen[near] = true;
                    own.push(near);
                }
            }
        }
        own
    }

    /// The pieces of ink from the left: what hangs together, with what stands above or below it
    /// (the dots of a colon; those of a percentage beside its stroke).
    pub fn pieces(&self) -> Vec<Piece> {
        let mut seen = vec![false; self.on.len()];
        let mut parts: Vec<Piece> = Vec::new();
        for start in 0..self.on.len() {
            if self.on[start] && !seen[start] {
                let own = self.around(start, &mut seen);
                parts.extend((own.len() >= SPECK).then(|| Piece::of(&own)));
            }
        }
        parts.sort_by_key(|p| std::cmp::Reverse(p.x.len()));
        let mut pieces: Vec<Piece> = Vec::new();
        for part in parts {
            let most = pieces.iter_mut().max_by_key(|p| p.over(&part));
            match most.filter(|p| p.over(&part) * 2 >= part.x.len()) {
                Some(piece) => piece.take(&part),
                None => pieces.push(part),
            }
        }
        let mut pieces: Vec<Piece> = pieces.iter().flat_map(|p| self.parted(p)).collect();
        pieces.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
        pieces
    }

    /// `piece` as the letters it consists of, when it is too wide for one: two that touch each
    /// other do so in few places, so it is parted where it has the least ink near the border.
    fn parted(&self, piece: &Piece) -> Vec<Piece> {
        let (w, h) = (piece.x.len() as f32, piece.y.len() as f32);
        let parts = (w / (WIDTH * h)).round() as usize;
        if h < LOW * ROWS as f32 || w < WIDE * h || parts < 2 {
            return vec![piece.clone()];
        }
        let ink = |x: &usize| self.column(*x).iter().filter(|on| **on).count();
        let border = |n: usize| {
            let middle = piece.x.start as f32 + w * n as f32 / parts as f32;
            let near = w / parts as f32 / 4.0;
            let around = (middle - near) as usize..(middle + near) as usize + 1;
            let far = |x: &usize| (*x as f32 - middle).abs();
            let least = around.min_by(|a, b| ink(a).cmp(&ink(b)).then(far(a).total_cmp(&far(b))));
            least.unwrap_or(middle as usize)
        };
        let mut borders = vec![piece.x.start];
        borders.extend((1..parts).map(border));
        borders.push(piece.x.end);
        let part = |pair: &[usize]| {
            let places = (pair[0] * ROWS..pair[1] * ROWS).filter(|place| self.on[*place]);
            Piece::of(&places.collect::<Vec<_>>())
        };
        borders
            .windows(2)
            .map(part)
            .filter(|p| !p.x.is_empty())
            .collect()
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
    let row = strip.h / ROWS as f32;
    let top = ((rows.start as f32 - around) * row).max(0.0);
    let ground = ((rows.end as f32 + around) * row).min(strip.h);
    // what has to stay is taken from both sides, as far as there is any
    let least = (least * strip.h).max(strip.w / longest).min(strip.h);
    let high = least.max(ground - top);
    let top = ((top + ground - high) / 2.0).clamp(0.0, strip.h - high);
    strip.rows(top, top + high)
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

/// A piece of ink.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    /// The columns it takes.
    pub x: Range<usize>,
    /// The rows it takes.
    pub y: Range<usize>,
    /// In every row of the line its first and its last column.
    rows: Vec<Option<(usize, usize)>>,
}

impl Piece {
    /// The piece of these places of an ink.
    fn of(places: &[usize]) -> Piece {
        let mut rows: Vec<Option<(usize, usize)>> = vec![None; ROWS];
        for (x, y) in places.iter().map(|p| (p / ROWS, p % ROWS)) {
            let (a, b) = rows[y].unwrap_or((x, x));
            rows[y] = Some((a.min(x), b.max(x)));
        }
        let mut piece = Piece {
            x: 0..0,
            y: 0..0,
            rows,
        };
        piece.measure();
        piece
    }

    /// Its columns and rows, from what stands in every row.
    fn measure(&mut self) {
        let taken = self.rows.iter().flatten();
        let (a, b) = taken.fold((usize::MAX, 0), |(a, b), r| (a.min(r.0), b.max(r.1 + 1)));
        self.x = a.min(b)..b;
        let parts = self.parts();
        self.y = match (parts.first(), parts.last()) {
            (Some(first), Some(last)) => first.start..last.end,
            _ => 0..0,
        };
    }

    /// `other` as a part of this one.
    fn take(&mut self, other: &Piece) {
        for (own, more) in self.rows.iter_mut().zip(&other.rows) {
            *own = match (*own, *more) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                (a, b) => a.or(b),
            };
        }
        self.measure();
    }

    /// How many columns it has in common with `other`.
    fn over(&self, other: &Piece) -> usize {
        let (from, to) = (self.x.start.max(other.x.start), self.x.end.min(other.x.end));
        to.saturating_sub(from)
    }

    /// Its rows without a break, from the top.
    pub fn parts(&self) -> Vec<Range<usize>> {
        let on: Vec<bool> = self.rows.iter().map(Option::is_some).collect();
        runs(&on)
    }

    /// The column in its middle.
    pub fn middle(&self) -> f32 {
        (self.x.start + self.x.end) as f32 / 2.0
    }

    /// Where its lowest quarter stands, as a part of its width from the left.
    pub fn foot(&self) -> f32 {
        let low = self.y.end - (self.y.len() / 4).max(1).min(self.y.len());
        let low: Vec<&(usize, usize)> = self.rows[low..self.y.end].iter().flatten().collect();
        let sum: usize = low.iter().map(|(a, b)| a + b + 1).sum();
        let middle = sum as f32 / 2.0 / low.len().max(1) as f32;
        (middle - self.x.start as f32) / self.x.len().max(1) as f32
    }

    /// How far a thin stroke leans to the right at its upper end, in columns; `None`: it is none.
    pub fn lean(&self, widest: f32) -> Option<f32> {
        let middle = |row: &Option<(usize, usize)>| {
            let (a, b) = (*row)?;
            ((b - a + 1) as f32 <= widest).then_some((a + b) as f32 / 2.0)
        };
        let middles = self.rows[self.y.clone()].iter().map(middle);
        let middles: Vec<f32> = middles.collect::<Option<_>>()?;
        let n = (middles.len() / 4).max(1);
        let mean = |m: &[f32]| m.iter().sum::<f32>() / n as f32;
        Some(mean(&middles[..n]) - mean(&middles[middles.len() - n..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Rect;

    /// A picture 400 x 48 with dark bars: columns, rows.
    fn drawn(bars: &[(Range<usize>, Range<usize>)]) -> (Picture, Strip) {
        let (w, h) = (400, ROWS);
        let mut rgb = vec![245u8; w * h * 3];
        for (x, y) in bars {
            for y in y.clone() {
                rgb[(y * w + x.start) * 3..(y * w + x.end) * 3].fill(20);
            }
        }
        let picture = Picture::new(w, h, rgb).unwrap_or_else(|| unreachable!());
        let whole = Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        };
        (picture, Strip::upright(whole))
    }

    #[test]
    fn a_strip_is_brought_close_to_its_writing() {
        // letters, the dot below one, and what hangs down from the line above
        let own = [(40..120, 18..32), (60..66, 35..38), (150..300, 18..32)];
        let line = [&own[..], &[(200..230, 0..5)]].concat();
        let (picture, strip) = drawn(&line);
        let near = close(&picture, strip, 0.3, 100.0);
        // rows 18 to 38, and a fifth of that above and below
        let (top, ground) = (near.y - near.h / 2.0, near.y + near.h / 2.0);
        assert!(
            (top - 14.0).abs() < 0.1 && (ground - 42.0).abs() < 0.1,
            "{near:?}"
        );
        assert_eq!((near.x, near.w), (strip.x, strip.w));
        // never closer than it is told, nor longer in proportion
        let least = close(&picture, strip, 0.8, 100.0);
        assert!((least.h - 0.8 * strip.h).abs() < 0.1, "{least:?}");
        assert_eq!(close(&picture, strip, 1.0, 100.0), strip, "all of it");
        assert!((close(&picture, strip, 0.3, 10.0).h - 40.0).abs() < 0.1);
        // a bare strip stays as it is
        let (picture, strip) = drawn(&[]);
        assert_eq!(close(&picture, strip, 0.3, 100.0), strip);
    }
}
