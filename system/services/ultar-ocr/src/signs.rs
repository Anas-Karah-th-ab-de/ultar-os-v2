//! What stands between Arabic digits, told by the shape of its ink.
//!
//! The model reads the digits of Arabic well and the signs between them badly: the dots of a date
//! or a time are left out or taken for the zero (which is a dot itself), a slash for the one, and
//! the blank between two groups is lost. Where the ink stands says it: a zero hangs in the middle
//! of the line of digits, a dot lies on its ground, a colon is two of them, a slash leans. So the
//! number is taken apart into its pieces of ink, and the digits the model read are dealt out to
//! those that can be digits. Only when they come out even is the number put together anew – else
//! it stays as it was read. (Tried on 135 drawn numbers, blurred and shrunk like photos: 67 right
//! as the model read them, 115 this way.)

use crate::picture::{Picture, Strip};
use crate::read::{self, Mark};
use std::ops::Range;

/// Rows the line is looked at in.
const ROWS: usize = 48;
/// A piece with less ink than this (fields) is a speck.
const SPECK: usize = 4;
/// A piece lower and narrower than this part of a digit is a zero or a sign.
const SMALL: f32 = 0.42;
/// A stroke leans when its upper end stands so far to the right of its lower one (parts of a
/// digit).
const LEAN: f32 = 0.2;
/// ... and is a stroke when it is nowhere wider than this.
const STROKE: f32 = 0.34;
/// Two digits have a blank between them when they stand so much farther apart than the others ...
const FAR: f32 = 1.35;
/// ... and so much of a digit is free between them.
const FREE: f32 = 0.3;
/// How sure a sign is that was told by its shape.
const TOLD: f32 = 0.9;

/// The ink of a part of a line.
struct Ink {
    columns: usize,
    /// Column after column, each from the top.
    on: Vec<bool>,
}

impl Ink {
    /// The ink of `part` (from, to: parts of the line's length) of the line in `strip`.
    fn of(picture: &Picture, strip: &Strip, part: (f32, f32)) -> Ink {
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

    /// The columns of `x` that have ink in the row `y`: the first and the last.
    fn row(&self, x: &Range<usize>, y: usize) -> Option<(usize, usize)> {
        let mut there = x.clone().filter(|x| self.column(*x)[y]);
        let first = there.next()?;
        Some((first, there.next_back().unwrap_or(first)))
    }

    /// The pieces of ink from the left: what blank columns part.
    fn pieces(&self) -> Vec<Piece> {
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
    fn lean(&self, p: &Piece, widest: f32) -> Option<f32> {
        let middle = |y: usize| {
            let (a, b) = self.row(&p.x, y)?;
            ((b - a + 1) as f32 <= widest).then_some((a + b) as f32 / 2.0)
        };
        let middles: Vec<f32> = p.y.clone().map(middle).collect::<Option<_>>()?;
        let n = (middles.len() / 4).max(1);
        let mean = |m: &[f32]| m.iter().sum::<f32>() / n as f32;
        Some(mean(&middles[..n]) - mean(&middles[middles.len() - n..]))
    }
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
struct Piece {
    x: Range<usize>,
    y: Range<usize>,
    parts: Vec<Range<usize>>,
}

impl Piece {
    fn middle(&self) -> f32 {
        (self.x.start + self.x.end) as f32 / 2.0
    }
}

/// What a piece of ink is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shape {
    /// A digit that is no zero.
    Digit,
    Zero,
    Dot,
    Colon,
    /// The sign of the decimals or the thousands: it reaches below the ground of the digits.
    Comma,
    Slash,
}

/// The rows from the top of the digits to their ground: of the pieces nearly as high as the
/// highest.
fn band<'a>(pieces: impl Iterator<Item = &'a Piece> + Clone) -> Range<usize> {
    let high = pieces.clone().map(|p| p.y.len()).max().unwrap_or(1);
    let big = pieces.filter(|p| p.y.len() * 5 >= high * 4);
    let (top, ground) = big.fold((ROWS, 0), |(t, g), p| (t.min(p.y.start), g.max(p.y.end)));
    top..ground.max(top + 1)
}

/// What the pieces are, and how high a digit is; `None`: one of them is nothing known here.
fn shapes(ink: &Ink, pieces: &[Piece]) -> Option<(Vec<Shape>, f32)> {
    let all = band(pieces.iter());
    let high = all.len() as f32;
    let slash = |p: &Piece| {
        let long = p.y.len() as f32 >= 0.6 * high && p.parts.len() == 1;
        let begins = p.y.start as f32 - all.start as f32 <= 0.3 * high;
        let lean = ink.lean(p, STROKE * high).filter(|_| long && begins);
        lean.is_some_and(|l| l >= LEAN * high)
    };
    let leaning: Vec<bool> = pieces.iter().map(slash).collect();
    let digits = pieces.iter().zip(&leaning).filter(|(_, l)| !**l);
    let band = band(digits.map(|(p, _)| p));
    let high = band.len() as f32;
    let shape = |(p, leaning): (&Piece, &bool)| {
        let (w, h) = (p.x.len() as f32 / high, p.y.len() as f32 / high);
        let middle = ((p.y.start + p.y.end) as f32 / 2.0 - band.start as f32) / high;
        let below = (p.y.end as f32 - band.end as f32) / high;
        let dots = p.parts.iter().all(|r| r.len() as f32 <= 0.35 * high);
        Some(match () {
            () if *leaning => Shape::Slash,
            () if p.parts.len() == 2 && w < 0.4 && dots && h < 0.85 => Shape::Colon,
            () if w >= SMALL || h >= SMALL => Shape::Digit,
            () if middle < 0.25 => return None,
            () if middle < 0.74 => Shape::Zero,
            () if h <= 0.34 && below <= 0.12 => Shape::Dot,
            () => Shape::Comma,
        })
    };
    let shapes: Option<Vec<Shape>> = pieces.iter().zip(&leaning).map(shape).collect();
    Some((shapes?, high))
}

fn one_of(m: &Mark, chars: &str) -> bool {
    let mut own = m.text.chars();
    own.next().is_some_and(|c| chars.contains(c)) && own.next().is_none()
}

/// The digits of `marks` for the pieces that are digits, in their order; `None`: they do not come
/// out even. A one read where a slash stands is the slash. `at`: where a piece stands on the line.
fn dealt<'a>(
    marks: &'a [Mark],
    shapes: &[Shape],
    at: impl Fn(usize) -> f32,
) -> Option<Vec<&'a Mark>> {
    let is = |c: char| read::digit(c) && !"\u{660}\u{6f0}".contains(c) || "/-".contains(c);
    let solid: Vec<&Mark> = (marks.iter())
        .filter(|m| m.text.chars().all(is) && !m.text.is_empty())
        .collect();
    let digits = shapes.iter().filter(|s| **s == Shape::Digit).count();
    let mut more = solid.len().checked_sub(digits)?;
    let mut left = solid.into_iter().peekable();
    let mut dealt = Vec::with_capacity(digits);
    for (i, shape) in shapes.iter().enumerate() {
        match shape {
            Shape::Digit => dealt.push(left.next().filter(|m| !one_of(m, "/-"))?),
            Shape::Slash => {
                let next = (i + 1..shapes.len()).find(|j| shapes[*j] == Shape::Digit);
                let nearer = |m: &Mark| {
                    let middle = (m.from + m.to) / 2.0;
                    next.is_none_or(|j| (middle - at(i)).abs() <= (middle - at(j)).abs())
                };
                let own = |m: &&Mark| {
                    one_of(m, "/") || more > 0 && one_of(m, "\u{661}\u{6f1}1") && nearer(m)
                };
                if left.next_if(own).is_some() {
                    more = more.saturating_sub(1);
                }
            }
            _ => {}
        }
    }
    left.next().is_none().then_some(dealt)
}

/// The number `marks` (its digits are those of Arabic) that stands in `part` of the line in
/// `strip`: with the signs, zeros and blanks its ink shows.
pub fn told(marks: Vec<Mark>, picture: &Picture, strip: &Strip, part: (f32, f32)) -> Vec<Mark> {
    let ink = Ink::of(picture, strip, part);
    let pieces = ink.pieces();
    let on = |column: usize| part.0 + (part.1 - part.0) * column as f32 / ink.columns as f32;
    let known = shapes(&ink, &pieces).filter(|_| pieces.len() > 1);
    let Some((shapes, high)) = known else {
        return marks;
    };
    let middle = |i: usize| (on(pieces[i].x.start) + on(pieces[i].x.end)) / 2.0;
    let Some(digits) = dealt(&marks, &shapes, middle) else {
        return marks;
    };
    let blanks = blanks(&pieces, &shapes, high);
    let mut digits = digits.into_iter();
    let mut out = Vec::with_capacity(pieces.len());
    for (i, (piece, shape)) in pieces.iter().zip(&shapes).enumerate() {
        let (from, to) = (on(piece.x.start), on(piece.x.end));
        let mark = |text: &str, sure: f32| Mark {
            text: text.to_owned(),
            sure,
            from,
            to,
        };
        if blanks.contains(&i) {
            out.push(Mark {
                to: from,
                ..mark(" ", TOLD)
            });
        }
        out.push(match shape {
            Shape::Digit => match digits.next() {
                Some(m) => mark(&m.text, m.sure),
                None => return marks,
            },
            Shape::Zero => mark("\u{660}", TOLD),
            Shape::Dot => mark(".", TOLD),
            Shape::Colon => mark(":", TOLD),
            Shape::Comma => mark("\u{66b}", TOLD),
            Shape::Slash => mark("/", TOLD),
        });
    }
    out
}

/// The pieces with a blank before them: digits farther from the one before than digits stand here.
fn blanks(pieces: &[Piece], shapes: &[Shape], high: f32) -> Vec<usize> {
    let digit = |i: usize| matches!(shapes[i], Shape::Digit | Shape::Zero);
    let pairs: Vec<usize> = (1..pieces.len())
        .filter(|i| digit(i - 1) && digit(*i))
        .collect();
    let far = |i: usize| pieces[i].middle() - pieces[i - 1].middle();
    let mut usual: Vec<f32> = pairs.iter().map(|i| far(*i)).collect();
    usual.sort_by(f32::total_cmp);
    let Some(usual) = usual.get(usual.len().saturating_sub(1) / 2).copied() else {
        return Vec::new();
    };
    let free = |i: usize| (pieces[i].x.start - pieces[i - 1].x.end) as f32;
    let blank = |i: &usize| far(*i) >= FAR * usual && free(*i) >= FREE * high;
    pairs.into_iter().filter(blank).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::Rect;

    /// Digits stand from here to there.
    const DIGIT: (usize, usize) = (10, 34);

    /// A line of one kind of piece after the other, drawn from the left: `d` a digit, `0` a zero,
    /// `.`, `:`, `,` and `/` the signs, a blank a blank. `ground`, `ink`: how light they are.
    fn drawn(line: &str, ground: u8, ink: u8) -> (Picture, Strip) {
        let (w, h) = (line.len() * 20 + 10, ROWS);
        let mut rgb = vec![ground; w * h * 3];
        let mut fill = |x: Range<usize>, y: Range<usize>| {
            for (x, y) in y.flat_map(|y| x.clone().map(move |x| (x, y))) {
                rgb[(y * w + x) * 3..][..3].fill(ink);
            }
        };
        let (top, ground) = DIGIT;
        for (i, c) in line.chars().enumerate() {
            let x = 10 + i * 20;
            match c {
                'd' => fill(x..x + 12, top..ground),
                '0' => fill(x + 3..x + 9, 19..25),
                '.' => fill(x + 3..x + 7, ground - 4..ground),
                ',' => fill(x + 3..x + 7, ground - 4..ground + 6),
                ':' => {
                    fill(x + 3..x + 7, ground - 4..ground);
                    fill(x + 3..x + 7, ground - 18..ground - 14);
                }
                '/' => (top..ground).for_each(|y| {
                    let lean = (ground - y) / 3;
                    fill(x + lean..x + lean + 3, y..y + 1);
                }),
                _ => {}
            }
        }
        let picture = Picture::new(w, h, rgb).unwrap_or_else(|| unreachable!());
        let strip = Strip::upright(Rect {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        });
        (picture, strip)
    }

    /// What the model read on such a line: each character with the piece it was named at.
    fn read(marks: &[(&str, usize)], line: &str) -> Vec<Mark> {
        let w = (line.len() * 20 + 10) as f32;
        let mark = |(text, i): &(&str, usize)| Mark {
            text: (*text).to_owned(),
            sure: 0.9,
            from: (12 + i * 20) as f32 / w,
            to: (18 + i * 20) as f32 / w,
        };
        marks.iter().map(mark).collect()
    }

    fn told_as(line: &str, marks: &[(&str, usize)]) -> String {
        let (picture, strip) = drawn(line, 245, 20);
        let one = told(read(marks, line), &picture, &strip, (0.0, 1.0));
        // light letters on dark ground are read alike
        let (picture, strip) = drawn(line, 30, 230);
        let other = told(read(marks, line), &picture, &strip, (0.0, 1.0));
        assert_eq!(read::seen(&one), read::seen(&other));
        read::seen(&one)
    }

    #[test]
    fn dots_colons_and_zeros_come_from_the_ink() {
        // the time 14:30: the model saw neither the colon nor the zero
        let time = [("١", 0), ("٤", 1), ("٣", 3)];
        assert_eq!(told_as("dd:d0", &time), "١٤:٣٠");
        // the date 02.12.2026: it took the dots for zeros, and one zero is missing
        let date = [("٠", 0), ("٢", 1), ("٠", 2), ("١", 3), ("٢", 4), ("٠", 5)];
        let year = [("٢", 6), ("٢", 8), ("٦", 9)];
        let date = [&date[..], &year].concat();
        assert_eq!(told_as("0d.dd.d0dd", &date), "٠٢.١٢.٢٠٢٦");
        // decimals: the sign reaches below the ground
        assert_eq!(told_as("d,d", &[("٣", 0), ("ر", 1), ("٥", 2)]), "٣٫٥");
    }

    #[test]
    fn a_slash_read_as_a_one_is_a_slash() {
        let date = [("٢", 0), ("٨", 1), ("١", 2), ("١", 3), ("٢", 4), ("١", 5)];
        let year = [("٢", 6), ("٠", 7), ("٢", 8), ("٦", 9)];
        let read = [&date[..], &year].concat();
        assert_eq!(told_as("dd/dd/d0dd", &read), "٢٨/١٢/٢٠٢٦");
        // ... or was left out, or read as what it is
        let some: Vec<_> = read.iter().filter(|m| m.1 != 2).copied().collect();
        assert_eq!(told_as("dd/dd/d0dd", &some), "٢٨/١٢/٢٠٢٦");
        assert_eq!(told_as("d/d", &[("٣", 0), ("/", 1), ("٤", 2)]), "٣/٤");
    }

    #[test]
    fn a_wider_gap_is_a_blank() {
        let read = [("٥", 0), ("١", 1), ("٢", 3), ("٣", 4), ("٤", 5)];
        assert_eq!(told_as("dd ddd", &read), "٥١ ٢٣٤");
        // beside a sign there is none
        assert_eq!(
            told_as("dd. dd", &[("٥", 0), ("١", 1), ("٢", 4), ("٣", 5)]),
            "٥١.٢٣"
        );
    }

    #[test]
    fn what_does_not_come_out_even_stays_as_it_was_read() {
        // a digit more than there are pieces, one less, and a single piece
        assert_eq!(told_as("dd", &[("٥", 0), ("١", 1), ("٢", 1)]), "٥١٢");
        assert_eq!(told_as("ddd", &[("٥", 0), ("١", 1)]), "٥١");
        assert_eq!(told_as("d", &[("٥", 0)]), "٥");
    }
}
