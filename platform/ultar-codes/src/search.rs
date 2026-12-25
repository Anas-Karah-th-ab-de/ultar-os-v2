//! The search for a bar code: which lines of the picture are read, and when a reading is believed.

use crate::line::{Line, Look};
use crate::{code128, code39, ean, Code, Kind};

/// What one line says, and how many runs of it that takes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Read {
    pub(crate) kind: Kind,
    pub(crate) text: String,
    pub(crate) runs: usize,
}

/// Lines read in each direction of the picture.
const LINES: usize = 48;
/// Shortest line that can hold a code, in pixels.
const LEAST: usize = 60;

/// A code read on one line: where the line lies and where on it the code begins and ends.
struct Seen {
    read: Read,
    at: usize,
    from: f32,
    to: f32,
}

/// Lines that must say the same before it is believed: a check digit catches nine of ten
/// misreadings, Code 39 has none.
fn needed(kind: Kind) -> usize {
    match kind {
        Kind::Code39 => 3,
        _ => 2,
    }
}

/// The bar code in the picture.
pub(crate) fn bars(gray: &[u8], w: usize, h: usize) -> Option<Code> {
    let level = |x: usize, y: usize| f32::from(gray[y * w + x]);
    let upright = |y: usize, x: usize| f32::from(gray[y * w + x]);
    across(w, h, level)
        .map(|(seen, first, last)| code(seen, corners(&first, &last)))
        .or_else(|| {
            let (seen, first, last) = across(h, w, upright)?;
            let turned = corners(&first, &last).map(|(x, y)| (y, x));
            // the picture's axes changed places: clockwise again, from the top left
            Some(code(seen, [turned[0], turned[3], turned[2], turned[1]]))
        })
}

fn code(read: Read, corners: [(f32, f32); 4]) -> Code {
    Code {
        kind: read.kind,
        text: read.text,
        corners,
    }
}

/// A strip between the first and the last line that said the same, clockwise from the top left.
fn corners(first: &Place, last: &Place) -> [(f32, f32); 4] {
    [
        (first.from, first.at),
        (first.to, first.at),
        (last.to, last.at),
        (last.from, last.at),
    ]
}

/// A line's place across the picture, and where on it the code lies.
struct Place {
    at: f32,
    from: f32,
    to: f32,
}

/// Reads lines of `long` pixels, `count` of them, from the middle outwards until enough say the
/// same; what they said and the outermost two of them.
fn across(
    long: usize,
    count: usize,
    pixel: impl Fn(usize, usize) -> f32,
) -> Option<(Read, Place, Place)> {
    if long < LEAST || count < 3 {
        return None;
    }
    let step = (count / LINES).max(2);
    let mut seen: Vec<Seen> = Vec::new();
    for n in 0..LINES.min(count / 2) {
        let away = n.div_ceil(2) * step;
        let at = match n % 2 {
            0 => Some(count / 2 + away),
            _ => (count / 2).checked_sub(away),
        };
        let Some(at) = at.filter(|at| (1..count - 1).contains(at)) else {
            continue;
        };
        let line = |i: usize| (pixel(i, at - 1) + pixel(i, at) + pixel(i, at + 1)) / 3.0;
        let line: Vec<f32> = (0..long).map(line).collect();
        let Some((read, from, to)) = one(&line) else {
            continue;
        };
        seen.push(Seen { read, at, from, to });
        let said = &seen[seen.len() - 1];
        let half = (said.to - said.from) / 2.0;
        let near = |s: &&Seen| (s.from - said.from).abs() < half && (s.to - said.to).abs() < half;
        let same = |s: &&Seen| s.read.kind == said.read.kind && s.read.text == said.read.text;
        let mut agree: Vec<&Seen> = seen.iter().filter(near).filter(same).collect();
        if agree.len() >= needed(said.read.kind) {
            agree.sort_by_key(|s| s.at);
            let place = |s: &Seen| Place {
                at: s.at as f32,
                from: s.from,
                to: s.to,
            };
            let (first, last) = (place(agree[0]), place(agree[agree.len() - 1]));
            return Some((said.read.clone(), first, last));
        }
    }
    None
}

/// The code on a line, and where it begins and ends.
fn one(pixels: &[f32]) -> Option<(Read, f32, f32)> {
    let length = pixels.len();
    let wide = Look {
        around: (length / 10).max(24),
        sharp: false,
    };
    let close = Look {
        around: (length / 28).max(16),
        sharp: true,
    };
    [wide, close].into_iter().find_map(|look| {
        let line = Line::of(pixels, look);
        let length = length as f32;
        read(&line).or_else(|| {
            let (read, from, to) = read(&line.turned(length))?;
            Some((read, length - to, length - from))
        })
    })
}

/// The first code of a line read in one direction.
fn read(line: &Line) -> Option<(Read, f32, f32)> {
    let runs = line.runs();
    (1..runs.len()).step_by(2).find_map(|at| {
        let read = ean::read(&runs, at)
            .or_else(|| code128::read(&runs, at))
            .or_else(|| code39::read(&runs, at))?;
        let (from, to) = (line.edges[at], line.edges[at + read.runs]);
        Some((read, from, to))
    })
}
